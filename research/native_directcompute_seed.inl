// Included by the existing DirectCompute helper: share its device selection and
// buffer implementation, and keep CUDA optional for every seed-search operation.
#include <array>
#include <memory>
#include <new>
#include <map>
#include <mutex>
#include "seed_collect_natural.h"
#include "seed_collect_r4.h"
#include "seed_collect_auxiliary.h"
#include "seed_filter_primary.h"
#include "seed_filter_auxiliary.h"
#include "seed_self_test.h"

namespace {
constexpr std::uint32_t SEED_SEARCH_ABI = 1u;
constexpr std::uint32_t SEED_COUNTERS = 68u;
constexpr std::uint32_t SEED_DISPATCH_ITEMS = 65536u;
struct SeedDevice {
    DeviceBundle bundle;
    std::array<ComPtr<ID3D11ComputeShader>, 6> shaders;
    bool self_tested = false;
};
std::mutex seed_mutex;
// Device caches live until the OS reclaims the process and are never destroyed.
// A static destructor would release the devices inside DLL_PROCESS_DETACH, where
// the driver's threads are already gone and the loader lock is held. AMD's driver
// then faults (process exit code 0xC0000409) or hangs when this DLL is unloaded.
auto& seed_devices = *new std::map<std::uint32_t, std::unique_ptr<SeedDevice>>;

SeedDevice* seed_device(std::uint32_t vendor, HRESULT* failure) {
    auto found = seed_devices.find(vendor);
    if (found != seed_devices.end()) {
        if (SUCCEEDED(found->second->bundle.device->GetDeviceRemovedReason())) return found->second.get();
        // A lost device owns no publishable window. Recreate and self-test on
        // the next request instead of advertising a permanently stale context.
        seed_devices.erase(found);
    }
    auto result = std::make_unique<SeedDevice>();
    if (!create_device(vendor, &result->bundle)) {
        *failure = DXGI_ERROR_NOT_FOUND;
        return nullptr;
    }
    struct ShaderBytes { const void* data; std::size_t size; };
    const ShaderBytes shaders[] = {
        {g_seed_collect_natural, sizeof(g_seed_collect_natural)},
        {g_seed_collect_r4, sizeof(g_seed_collect_r4)},
        {g_seed_collect_auxiliary, sizeof(g_seed_collect_auxiliary)},
        {g_seed_filter_primary, sizeof(g_seed_filter_primary)},
        {g_seed_filter_auxiliary, sizeof(g_seed_filter_auxiliary)},
        {g_seed_self_test, sizeof(g_seed_self_test)},
    };
    for (std::size_t i = 0; i < std::size(shaders); ++i) {
        *failure = result->bundle.device->CreateComputeShader(
            shaders[i].data, shaders[i].size, nullptr, &result->shaders[i]);
        if (FAILED(*failure)) return nullptr;
    }
    auto pointer = result.get();
    seed_devices.emplace(vendor, std::move(result));
    return pointer;
}

std::uint64_t run_seed_search(
    SeedDevice& device, const std::uint32_t* words, std::uint32_t word_count,
    std::uint64_t start, std::uint64_t stop, std::uint32_t capacity,
    std::uint32_t* output, std::uint64_t* stages, std::uint32_t stage_count,
    HRESULT* failure) {
    auto* gpu = device.bundle.device.Get();
    auto* context = device.bundle.context.Get();
    ComPtr<ID3D11Buffer> input, results, counters, constants, natural;
    ComPtr<ID3D11ShaderResourceView> input_view, natural_view;
    ComPtr<ID3D11UnorderedAccessView> result_view, counter_view, natural_output;
    if (!create_structured_buffer(gpu, words, word_count, &input, &input_view) ||
        !create_output_buffer(gpu, std::max(capacity, 1u), &results, &result_view) ||
        !create_output_u32_buffer(gpu, SEED_COUNTERS, &counters, &counter_view)) {
        *failure = E_OUTOFMEMORY;
        return ERROR_RESULT;
    }
    D3D11_BUFFER_DESC description{};
    description.ByteWidth = 16u;
    description.Usage = D3D11_USAGE_DEFAULT;
    description.BindFlags = D3D11_BIND_CONSTANT_BUFFER;
    *failure = gpu->CreateBuffer(&description, nullptr, &constants);
    if (FAILED(*failure)) return ERROR_RESULT;
    const UINT zeros[4] = {};
    ID3D11Buffer* uniform[] = {constants.Get()};
    context->CSSetConstantBuffers(0u, 1u, uniform);
    auto dispatch = [&](std::uint32_t operation, std::uint64_t first,
                        std::uint64_t last, std::uint32_t result_capacity,
                        ID3D11UnorderedAccessView* result) {
        context->ClearUnorderedAccessViewUint(counter_view.Get(), zeros);
        ID3D11ShaderResourceView* inputs[] = {input_view.Get(), natural_view.Get()};
        ID3D11UnorderedAccessView* outputs[] = {result, counter_view.Get()};
        context->CSSetShaderResources(0u, 2u, inputs);
        context->CSSetUnorderedAccessViews(0u, 2u, outputs, nullptr);
        context->CSSetShader(device.shaders[operation].Get(), nullptr, 0u);
        const std::uint32_t threads = operation == 2u || operation == 4u ? 64u : 256u;
        for (std::uint64_t base = first; base < last;) {
            const auto count = static_cast<std::uint32_t>(
                std::min<std::uint64_t>(last - base, SEED_DISPATCH_ITEMS));
            const std::uint32_t values[] = {
                static_cast<std::uint32_t>(base), count, result_capacity,
                static_cast<std::uint32_t>(base)};
            context->UpdateSubresource(constants.Get(), 0u, nullptr, values, 0u, 0u);
            context->Dispatch(operation == 5u ? 1u : (count + threads - 1u) / threads, 1u, 1u);
            base += count;
        }
        ID3D11UnorderedAccessView* no_outputs[] = {nullptr, nullptr};
        ID3D11ShaderResourceView* no_inputs[] = {nullptr, nullptr};
        context->CSSetUnorderedAccessViews(0u, 2u, no_outputs, nullptr);
        context->CSSetShaderResources(0u, 2u, no_inputs);
    };
    std::uint64_t dispatch_start = start, dispatch_stop = stop;
    if (words[0] == 2u) {
        // Compact natural seeds first, as CUDA does. Running the large enemy
        // matcher on sparse pivot threads wastes registers and integrated-GPU
        // bandwidth even when most threads return before evaluating a row.
        const auto natural_capacity = static_cast<std::uint32_t>(stop - start);
        description = {};
        description.ByteWidth = std::max(natural_capacity, 1u) * 8u;
        description.Usage = D3D11_USAGE_DEFAULT;
        description.BindFlags = D3D11_BIND_UNORDERED_ACCESS | D3D11_BIND_SHADER_RESOURCE;
        description.MiscFlags = D3D11_RESOURCE_MISC_BUFFER_STRUCTURED;
        description.StructureByteStride = 8u;
        *failure = gpu->CreateBuffer(&description, nullptr, &natural);
        if (FAILED(*failure)) return ERROR_RESULT;
        *failure = gpu->CreateUnorderedAccessView(natural.Get(), nullptr, &natural_output);
        if (FAILED(*failure)) return ERROR_RESULT;
        dispatch(0u, start, stop, natural_capacity, natural_output.Get());
        std::uint32_t natural_count = 0u;
        if (!read_buffer(gpu, context, counters.Get(), &natural_count, sizeof(natural_count)) ||
            natural_count > natural_capacity) {
            *failure = E_FAIL;
            return ERROR_RESULT;
        }
        *failure = gpu->CreateShaderResourceView(natural.Get(), nullptr, &natural_view);
        if (FAILED(*failure)) return ERROR_RESULT;
        dispatch_start = 0u;
        dispatch_stop = natural_count;
    }
    dispatch(words[0], dispatch_start, dispatch_stop, capacity, result_view.Get());
    std::uint32_t observed[SEED_COUNTERS] = {};
    if (!read_buffer(gpu, context, counters.Get(), observed, sizeof(observed))) {
        *failure = gpu->GetDeviceRemovedReason();
        if (SUCCEEDED(*failure)) *failure = E_FAIL;
        return ERROR_RESULT;
    }
    const std::uint64_t count = words[0] == 3u || words[0] == 4u
        ? stop - start : observed[0];
    if (count > capacity) {
        *failure = HRESULT_FROM_WIN32(ERROR_INSUFFICIENT_BUFFER);
        return ERROR_RESULT;
    }
    if (count != 0u && !read_buffer(gpu, context, results.Get(), output,
            static_cast<std::uint32_t>(count) * 2u * sizeof(std::uint32_t))) {
        *failure = gpu->GetDeviceRemovedReason();
        if (SUCCEEDED(*failure)) *failure = E_FAIL;
        return ERROR_RESULT;
    }
    for (std::uint32_t i = 0; i < stage_count; ++i) stages[i] = observed[i + 1u];
    *failure = S_OK;
    return count;
}

bool seed_self_test(SeedDevice& device, HRESULT* failure) {
    if (device.self_tested) return true;
    std::uint32_t words[48] = {5u};
    std::uint32_t output[2] = {};
    const auto count = run_seed_search(device, words, 48u, 0u, 1u, 1u,
        output, nullptr, 0u, failure);
    device.self_tested = count == 1u && output[0] == (0x10DCDu * 0x12345678u + 1u)
        && output[1] == 0x12345678u;
    if (!device.self_tested && SUCCEEDED(*failure)) *failure = E_FAIL;
    return device.self_tested;
}
} // namespace

extern "C" __declspec(dllexport) int d3d11_seed_search_abi_version() {
    return SEED_SEARCH_ABI;
}
extern "C" __declspec(dllexport) int d3d11_seed_search_available(std::uint32_t vendor) {
    std::lock_guard<std::mutex> lock(seed_mutex);
    HRESULT failure = S_OK;
    auto* device = seed_device(vendor, &failure);
    return device && seed_self_test(*device, &failure) ? 1 : 0;
}
extern "C" __declspec(dllexport) std::uint64_t execute_seed_search_d3d11(
    const std::uint32_t* words, std::uint32_t word_count,
    std::uint64_t start, std::uint64_t stop, std::uint32_t capacity,
    std::uint32_t* output, std::uint64_t* stages, std::uint32_t stage_count,
    std::uint32_t vendor, std::uint32_t* used_vendor, std::int32_t* error) {
    if (!error) return ERROR_RESULT;
    *error = E_INVALIDARG;
    if (!words || word_count < 48u || words[0] >= 5u || !output || !used_vendor ||
        start > stop || stop > 0x100000000ull || stop - start > 50000000ull ||
        capacity == 0u || capacity > 4000000u || stage_count >= SEED_COUNTERS ||
        (stage_count != 0u && !stages)) return ERROR_RESULT;
    std::lock_guard<std::mutex> lock(seed_mutex);
    HRESULT failure = S_OK;
    auto* device = seed_device(vendor, &failure);
    if (!device || !seed_self_test(*device, &failure)) {
        *error = failure;
        return ERROR_RESULT;
    }
    *used_vendor = device->bundle.vendor_id;
    const auto count = run_seed_search(*device, words, word_count, start, stop,
        capacity, output, stages, stage_count, &failure);
    *error = failure;
    return count;
}


#include "pc3_enumerate.h"
#include "pc3_effects.h"
#include "pc3_auxiliary.h"
#include "pc3_collect.h"
#include "pc3_filter.h"
#include "pc3_self_test.h"

namespace {
namespace pc3 = pc3_host;

inline void pc3_d3d_plan_digest(const uint32_t* words, size_t count, uint64_t& lo, uint64_t& hi) noexcept {
    uint64_t h1 = 0xcbf29ce484222325ull;
    uint64_t h2 = 0x9e3779b97f4a7c15ull;
    const size_t pairs = count / 2u;
    for (size_t i = 0u; i < pairs; ++i) {
        uint64_t v = 0;
        std::memcpy(&v, words + i * 2u, sizeof(v));
        h1 ^= v;
        h1 *= 0x100000001b3ull;
        h2 ^= (v + 0x9e3779b97f4a7c15ull + (h2 << 6) + (h2 >> 2));
    }
    if (count & 1u) {
        const uint64_t tail = words[count - 1u];
        h1 ^= tail;
        h1 *= 0x100000001b3ull;
        h2 ^= (tail + 0x9e3779b97f4a7c15ull + (h2 << 6) + (h2 >> 2));
    }
    lo = h1;
    hi = h2;
}

inline bool pc3_plan_has_aux_criteria(const pc3::Plan& plan) noexcept {
    const uint32_t g_off = plan.offset(Pc3CriteriaGroups);
    const uint32_t g_n = plan.count(Pc3CriteriaGroups);
    for (uint32_t i = 0u; i < g_n; ++i) {
        const uint32_t kind = plan.words[g_off + 4u * i];
        if (kind == 6u || kind == 7u || kind == 10u) return true;
    }
    return false;
}

inline bool pc3_create_staging_buffer(ID3D11Device* gpu, uint32_t bytes, ComPtr<ID3D11Buffer>& out) {
    D3D11_BUFFER_DESC desc{};
    desc.ByteWidth = bytes;
    desc.Usage = D3D11_USAGE_STAGING;
    desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
    return SUCCEEDED(gpu->CreateBuffer(&desc, nullptr, out.ReleaseAndGetAddressOf()));
}

inline bool pc3_read_prefix(ID3D11DeviceContext* ctx, ID3D11Buffer* src, ID3D11Buffer* staging,
                            void* dst, uint32_t bytes) {
    D3D11_BOX box{0u, 0u, 0u, bytes, 1u, 1u};
    ctx->CopySubresourceRegion(staging, 0u, 0u, 0u, 0u, src, 0u, &box);
    D3D11_MAPPED_SUBRESOURCE mapped{};
    if (FAILED(ctx->Map(staging, 0u, D3D11_MAP_READ, 0u, &mapped))) return false;
    std::memcpy(dst, mapped.pData, bytes);
    ctx->Unmap(staging, 0u);
    return true;
}

struct Pc3D3DPlanSlot {
    ComPtr<ID3D11Buffer> buffer;
    ComPtr<ID3D11ShaderResourceView> view;
    std::vector<uint32_t> shadow;
    uint64_t digest_lo = 0;
    uint64_t digest_hi = 0;
    uint64_t family_end = 0;
    uint64_t last_used = 0;
    bool has_aux_criteria = true;
};

struct Pc3D3DDevice {
    static constexpr size_t kPlanCacheSlots = 4;
    DeviceBundle bundle;
    std::array<ComPtr<ID3D11ComputeShader>, 6> shaders;
    bool tested = false;

    Pc3D3DPlanSlot plans[kPlanCacheSlots];
    uint64_t use_clock = 0;

    ComPtr<ID3D11Buffer> compact;
    ComPtr<ID3D11UnorderedAccessView> compact_view;
    ComPtr<ID3D11Buffer> totals;
    ComPtr<ID3D11UnorderedAccessView> total_view;
    ComPtr<ID3D11Buffer> totals_staging;
    ComPtr<ID3D11Buffer> uniform;

    ComPtr<ID3D11Buffer> records;
    ComPtr<ID3D11UnorderedAccessView> record_view;
    uint32_t records_cap = 0;

    ComPtr<ID3D11Buffer> results;
    ComPtr<ID3D11UnorderedAccessView> result_view;
    ComPtr<ID3D11Buffer> results_staging;
    uint32_t results_cap = 0;

    ComPtr<ID3D11Buffer> seeds;
    ComPtr<ID3D11ShaderResourceView> seed_view;
    uint32_t seeds_cap = 0;

    bool ensure_fixed(HRESULT& failure) {
        if (compact && compact_view && totals && total_view && totals_staging && uniform) {
            return true;
        }
        // Publish complete resource sets only. The driver may create a buffer
        // successfully and then reject either its UAV or its staging copy.
        auto* gpu = bundle.device.Get();
        ComPtr<ID3D11Buffer> next_compact, next_totals, next_staging, next_uniform;
        ComPtr<ID3D11UnorderedAccessView> next_compact_view, next_total_view;
        if (!create_output_u32_buffer(gpu, 1u, &next_compact, &next_compact_view) ||
            !create_output_u32_buffer(gpu, pc3::counters, &next_totals, &next_total_view) ||
            !pc3_create_staging_buffer(gpu, pc3::counters * sizeof(uint32_t), next_staging)) {
            failure = E_OUTOFMEMORY;
            return false;
        }
        D3D11_BUFFER_DESC desc{};
        desc.ByteWidth = sizeof(pc3::Dispatch);
        desc.Usage = D3D11_USAGE_DEFAULT;
        desc.BindFlags = D3D11_BIND_CONSTANT_BUFFER;
        failure = gpu->CreateBuffer(&desc, nullptr, next_uniform.GetAddressOf());
        if (FAILED(failure)) return false;
        compact = std::move(next_compact);
        compact_view = std::move(next_compact_view);
        totals = std::move(next_totals);
        total_view = std::move(next_total_view);
        totals_staging = std::move(next_staging);
        uniform = std::move(next_uniform);
        return true;
    }

    bool ensure_records(uint32_t need, HRESULT& failure) {
        if (need <= records_cap && records) return true;
        const uint32_t alloc = ((need + 4095u) / 4096u) * 4096u;
        D3D11_BUFFER_DESC desc{};
        desc.ByteWidth = alloc * 20u;
        desc.Usage = D3D11_USAGE_DEFAULT;
        desc.BindFlags = D3D11_BIND_UNORDERED_ACCESS;
        desc.MiscFlags = D3D11_RESOURCE_MISC_BUFFER_STRUCTURED;
        desc.StructureByteStride = 20u;
        ComPtr<ID3D11Buffer> buf;
        ComPtr<ID3D11UnorderedAccessView> view;
        failure = bundle.device->CreateBuffer(&desc, nullptr, buf.GetAddressOf());
        if (FAILED(failure)) return false;
        failure = bundle.device->CreateUnorderedAccessView(buf.Get(), nullptr, view.GetAddressOf());
        if (FAILED(failure)) return false;
        records = std::move(buf);
        record_view = std::move(view);
        records_cap = alloc;
        return true;
    }

    bool ensure_results(uint32_t need, HRESULT& failure) {
        if (need <= results_cap && results && results_staging) return true;
        const uint32_t alloc = ((std::max(need, 1u) + 4095u) / 4096u) * 4096u;
        ComPtr<ID3D11Buffer> buf, staging;
        ComPtr<ID3D11UnorderedAccessView> view;
        if (!create_output_u32_buffer(bundle.device.Get(), alloc, &buf, &view) ||
            !pc3_create_staging_buffer(bundle.device.Get(), alloc * sizeof(uint32_t), staging)) {
            failure = E_OUTOFMEMORY;
            return false;
        }
        results = std::move(buf);
        result_view = std::move(view);
        results_staging = std::move(staging);
        results_cap = alloc;
        return true;
    }

    bool ensure_seeds(uint32_t need, HRESULT& failure) {
        if (need <= seeds_cap && seeds) return true;
        const uint32_t alloc = ((std::max(need, 1u) + 4095u) / 4096u) * 4096u;
        D3D11_BUFFER_DESC desc{};
        desc.ByteWidth = alloc * sizeof(uint32_t);
        desc.Usage = D3D11_USAGE_DEFAULT;
        desc.BindFlags = D3D11_BIND_SHADER_RESOURCE;
        desc.MiscFlags = D3D11_RESOURCE_MISC_BUFFER_STRUCTURED;
        desc.StructureByteStride = sizeof(uint32_t);
        ComPtr<ID3D11Buffer> buf;
        ComPtr<ID3D11ShaderResourceView> view;
        failure = bundle.device->CreateBuffer(&desc, nullptr, buf.GetAddressOf());
        if (FAILED(failure)) return false;
        D3D11_SHADER_RESOURCE_VIEW_DESC vdesc{};
        vdesc.Format = DXGI_FORMAT_UNKNOWN;
        vdesc.ViewDimension = D3D11_SRV_DIMENSION_BUFFER;
        vdesc.Buffer.NumElements = alloc;
        failure = bundle.device->CreateShaderResourceView(buf.Get(), &vdesc, view.GetAddressOf());
        if (FAILED(failure)) return false;
        seeds = std::move(buf);
        seed_view = std::move(view);
        seeds_cap = alloc;
        return true;
    }

    uint32_t get_or_upload_plan(const pc3::Plan& plan, bool filtering,
                                uint64_t start, uint64_t stop,
                                ID3D11ShaderResourceView** out_view,
                                bool& out_has_aux, HRESULT& failure) {
        if (!plan.words || plan.size < pc3::header_words) return Pc3Invalid;
        const size_t bytes = size_t(plan.size) * sizeof(uint32_t);
        uint64_t dlo = 0, dhi = 0;
        pc3_d3d_plan_digest(plan.words, plan.size, dlo, dhi);
        for (auto& slot : plans) {
            if (slot.view &&
                slot.shadow.size() == plan.size &&
                slot.digest_lo == dlo &&
                slot.digest_hi == dhi &&
                std::memcmp(slot.shadow.data(), plan.words, bytes) == 0) {
                const uint32_t bounds = pc3::validate_window_bounds(slot.family_end, filtering, start, stop);
                if (bounds != Pc3Ok) return bounds;
                slot.last_used = ++use_clock;
                *out_view = slot.view.Get();
                out_has_aux = slot.has_aux_criteria;
                return Pc3Ok;
            }
        }
        const uint32_t val = pc3::validate(plan, filtering, start, stop);
        if (val != Pc3Ok) return val;

        size_t victim = 0;
        for (size_t i = 1; i < kPlanCacheSlots; ++i) {
            if (!plans[i].view) { victim = i; break; }
            if (plans[i].last_used < plans[victim].last_used) victim = i;
        }
        std::vector<uint32_t> new_shadow(plan.words, plan.words + plan.size);
        ComPtr<ID3D11Buffer> buf;
        ComPtr<ID3D11ShaderResourceView> view;
        if (!create_structured_buffer(bundle.device.Get(), plan.words, plan.size, &buf, &view)) {
            failure = E_OUTOFMEMORY;
            return Pc3DeviceFailure;
        }
        auto& slot = plans[victim];
        slot.buffer = std::move(buf);
        slot.view = std::move(view);
        slot.shadow.swap(new_shadow);
        slot.digest_lo = dlo;
        slot.digest_hi = dhi;
        slot.family_end = pc3::compute_family_end(plan);
        slot.has_aux_criteria = pc3_plan_has_aux_criteria(plan);
        slot.last_used = ++use_clock;
        *out_view = slot.view.Get();
        out_has_aux = slot.has_aux_criteria;
        return Pc3Ok;
    }
};
std::mutex pc3_mutex;
// Never destroyed, for the same reason as seed_devices.
auto& pc3_devices = *new std::map<uint32_t,std::unique_ptr<Pc3D3DDevice>>;

Pc3D3DDevice* pc3_d3d_device(uint32_t vendor, HRESULT& failure) {
    auto loaded=pc3_devices.find(vendor);
    if (loaded!=pc3_devices.end()) {
        if (SUCCEEDED(loaded->second->bundle.device->GetDeviceRemovedReason()))
            return loaded->second.get();
        pc3_devices.erase(loaded);
    }
    auto device=std::make_unique<Pc3D3DDevice>();
    if (!create_device(vendor,&device->bundle)) { failure=DXGI_ERROR_NOT_FOUND; return nullptr; }
    const struct { const void* data; size_t size; } shaders[]={
        {g_pc3_enumerate,sizeof(g_pc3_enumerate)},
        {g_pc3_effects,sizeof(g_pc3_effects)},
        {g_pc3_auxiliary,sizeof(g_pc3_auxiliary)},
        {g_pc3_collect,sizeof(g_pc3_collect)},
        {g_pc3_filter,sizeof(g_pc3_filter)},
        {g_pc3_self_test,sizeof(g_pc3_self_test)},
    };
    for (size_t i=0; i<std::size(shaders); ++i) {
        failure=device->bundle.device->CreateComputeShader(shaders[i].data,shaders[i].size,
                                                           nullptr,&device->shaders[i]);
        if (FAILED(failure)) return nullptr;
    }
    auto* result=device.get();
    pc3_devices.emplace(vendor,std::move(device));
    return result;
}

uint32_t pc3_d3d_test(Pc3D3DDevice& d, HRESULT& failure) {
    if (d.tested) return Pc3Ok;
    auto* gpu=d.bundle.device.Get();
    auto* ctx=d.bundle.context.Get();
    ComPtr<ID3D11Buffer> out;
    ComPtr<ID3D11UnorderedAccessView> view;
    if (!create_output_u32_buffer(gpu,4,&out,&view)) {
        failure=E_OUTOFMEMORY;
        return Pc3DeviceFailure;
    }
    ID3D11UnorderedAccessView* uav=view.Get();
    ctx->CSSetUnorderedAccessViews(7,1,&uav,nullptr);
    ctx->CSSetShader(d.shaders[5].Get(),nullptr,0);
    ctx->Dispatch(1,1,1);
    uav=nullptr;
    ctx->CSSetUnorderedAccessViews(7,1,&uav,nullptr);
    ctx->CSSetShader(nullptr,nullptr,0);
    uint32_t observed[4]={};
    if (!read_buffer(gpu,ctx,out.Get(),observed,sizeof(observed))) {
        failure=gpu->GetDeviceRemovedReason();
        if (SUCCEEDED(failure)) failure=E_FAIL;
        return Pc3DeviceFailure;
    }
    d.tested=pc3::probe_answers(observed);
    return d.tested ? Pc3Ok : Pc3EvaluationFault;
}

uint32_t pc3_run_d3d(const pc3::Plan& plan, bool filtering, uint64_t start, uint64_t stop,
                     uint32_t capacity, uint32_t vendor, const uint32_t* seeds,
                     void* output, Pc3PageInfo& info) try {
    uint32_t stats[pc3::counters]={};
    std::lock_guard<std::mutex> lock(pc3_mutex);
    info.native_stage=Pc3Upload;
    HRESULT failure=S_OK;
    auto record_failure=[&](HRESULT code) {
        info.native_code=static_cast<uint32_t>(code);
        return Pc3DeviceFailure;
    };
    auto* d=pc3_d3d_device(vendor,failure);
    if (!d) return record_failure(failure);
    auto* gpu=d->bundle.device.Get();
    auto* ctx=d->bundle.context.Get();

    ID3D11ShaderResourceView* plan_view = nullptr;
    bool has_aux_criteria = true;
    const uint32_t plan_status = d->get_or_upload_plan(
        plan, filtering, start, stop, &plan_view, has_aux_criteria, failure);
    if (plan_status != Pc3Ok) {
        if (plan_status == Pc3DeviceFailure) return record_failure(failure);
        info.native_stage = Pc3NoStage;
        return plan_status;
    }
    if (start==stop) return pc3::complete(info,start,stop,capacity,stats);

    const auto count=static_cast<uint32_t>(stop-start);
    const uint32_t result_need = filtering ? count : std::max(1u, capacity * 2u);
    // Bound shader work even for an ABI caller passing a whole search page.
    // An explicit filter may supply only valid seeds, unlike enumeration.
    constexpr uint32_t max_trials = 16384u;
    constexpr uint32_t max_filter_seeds = 1024u;
    const uint32_t batch_limit = filtering ? max_filter_seeds : max_trials;
    const uint32_t record_need = std::min(count, batch_limit);
    if (!d->ensure_fixed(failure) ||
        !d->ensure_records(record_need, failure) ||
        !d->ensure_results(result_need, failure) ||
        (filtering && !d->ensure_seeds(count, failure))) {
        return record_failure(failure);
    }
    if (filtering && count != 0u) {
        D3D11_BOX box{0u, 0u, 0u, count * uint32_t(sizeof(uint32_t)), 1u, 1u};
        ctx->UpdateSubresource(d->seeds.Get(), 0u, &box, seeds, 0u, 0u);
    }

    const UINT zeros[4]={};
    ctx->ClearUnorderedAccessViewUint(d->total_view.Get(),zeros);
    if (filtering) ctx->ClearUnorderedAccessViewUint(d->result_view.Get(),zeros);
    ID3D11Buffer* constant=d->uniform.Get();
    ID3D11ShaderResourceView* inputs[]={plan_view, filtering ? d->seed_view.Get() : nullptr};
    ID3D11UnorderedAccessView* outputs[]={
        d->record_view.Get(), d->compact_view.Get(), d->total_view.Get(), d->result_view.Get()
    };
    ctx->CSSetConstantBuffers(1,1,&constant);
    ctx->CSSetShaderResources(4,2,inputs);
    const bool total_aux = (plan.words[13] & PC3_PLAN_FLAG_TOTAL_AUXILIARY) != 0u;
    const bool skip_aux = total_aux && !has_aux_criteria;
    info.native_stage=Pc3Dispatch;
    for (uint64_t first=start; first<stop;) {
        const uint64_t batch_stop = first + std::min<uint64_t>(stop-first, batch_limit);
        auto batch=pc3::dispatch(plan,first,batch_stop,start,capacity,filtering);
        batch.reserved0 = skip_aux ? 1u : 0u;
        ctx->UpdateSubresource(d->uniform.Get(),0,nullptr,&batch,0,0);
        ctx->ClearUnorderedAccessViewUint(d->compact_view.Get(),zeros);
        const uint32_t grid=(batch.count+pc3::lanes-1)/pc3::lanes;
        const unsigned stages[]={0,1,2,filtering ? 4u : 3u};
        for (unsigned stage : stages) {
            if (stage == 2u && skip_aux) continue;
            ctx->CSSetUnorderedAccessViews(4,4,outputs,nullptr);
            ctx->CSSetShader(d->shaders[stage].Get(),nullptr,0);
            ctx->Dispatch(grid,1,1);
            ID3D11UnorderedAccessView* unbound[4]={};
            ctx->CSSetUnorderedAccessViews(4,4,unbound,nullptr);
        }
        first+=batch.count;
    }
    ID3D11ShaderResourceView* no_inputs[2]={};
    ctx->CSSetShaderResources(4,2,no_inputs);
    constant=nullptr;
    ctx->CSSetConstantBuffers(1,1,&constant);
    ctx->CSSetShader(nullptr,nullptr,0);
    failure=gpu->GetDeviceRemovedReason();
    if (FAILED(failure)) return record_failure(failure);

    info.native_stage=Pc3Readback;
    const bool counters_ok=pc3_read_prefix(
        ctx, d->totals.Get(), d->totals_staging.Get(), stats, sizeof(stats));
    const uint32_t result_words=filtering ? count : 2*stats[0];
    if (!counters_ok || (!stats[6] && stats[0]<=capacity && result_words &&
        !pc3_read_prefix(ctx, d->results.Get(), d->results_staging.Get(), output,
                         result_words*sizeof(uint32_t)))) {
        failure=gpu->GetDeviceRemovedReason();
        return record_failure(FAILED(failure) ? failure : E_FAIL);
    }
    return pc3::complete(info,start,stop,capacity,stats);
} catch (const std::bad_alloc&) {
    info.native_code = static_cast<uint32_t>(E_OUTOFMEMORY);
    return Pc3DeviceFailure;
} catch (...) {
    // Never unwind C++ allocation or lock failures across the worker ABI.
    info.native_code = static_cast<uint32_t>(E_FAIL);
    return Pc3DeviceFailure;
}
} // namespace

extern "C" __declspec(dllexport) uint32_t pc3_seed_search_abi_version_d3d11() {
    return PC3_SEED_SEARCH_ABI;
}
extern "C" __declspec(dllexport) uint32_t pc3_seed_search_probe_d3d11(uint32_t vendor, Pc3Caps* caps) try {
    if (!caps || caps->struct_bytes!=sizeof(Pc3Caps)) return Pc3Invalid;
    *caps={}; caps->struct_bytes=sizeof(Pc3Caps);
    std::lock_guard<std::mutex> lock(pc3_mutex);
    HRESULT failure=S_OK;
    auto* device=pc3_d3d_device(vendor,failure);
    if (!device) return Pc3DeviceFailure;
    const auto status=pc3_d3d_test(*device,failure);
    if (status==Pc3Ok) pc3::caps(*caps,2);
    return status;
} catch (...) {
    return Pc3DeviceFailure;
}
extern "C" __declspec(dllexport) uint32_t pc3_seed_search_collect_d3d11(
    const uint32_t* words, uint32_t size, const Pc3Window* w, Pc3Hit* hits, Pc3PageInfo* info) {
    if (!pc3::begin(info,2) || !pc3::window(w,hits)) return Pc3Invalid;
    const pc3::Plan plan{words,size};
    return pc3_run_d3d(plan,false,w->start_flat,w->stop_flat,w->output_capacity,
                      w->preferred_vendor,nullptr,hits,*info);
}
extern "C" __declspec(dllexport) uint32_t pc3_seed_search_filter_d3d11(
    const uint32_t* words, uint32_t size, uint32_t vendor, const uint32_t* seeds, uint32_t count,
    uint32_t* outcomes, Pc3PageInfo* info) {
    if (!pc3::begin(info,2) || (count && (!seeds || !outcomes))) return Pc3Invalid;
    const pc3::Plan plan{words,size};
    return pc3_run_d3d(plan,true,0,count,count,vendor,seeds,outcomes,*info);
}
