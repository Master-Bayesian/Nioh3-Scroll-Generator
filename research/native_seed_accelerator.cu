#include <cstddef>
#include <cstdint>

#include <cuda_runtime.h>

#pragma pack(push, 1)
struct SpecialRuleInput {
    std::uint16_t key;
    std::uint16_t weight;
    float cost;
    std::uint16_t conflict_identity_0;
    std::uint16_t conflict_identity_1;
    std::uint8_t active_conflict_mask;
    std::uint8_t scratch_bit;
    std::uint16_t reserved;
};
#pragma pack(pop)

static_assert(sizeof(SpecialRuleInput) == 16u, "special-rule ABI changed");

namespace {

constexpr std::uint32_t kLcgInverse = 0xA5E2A705u;
constexpr std::uint32_t kLcgMultiplier = 0x00010DCDu;
constexpr std::uint32_t kAuxiliaryModeSeedMaskLow = 0x01E3C78Fu;
constexpr std::uint32_t kAuxiliaryModeSeedMaskHigh = 0x00E1C387u;
constexpr int kSeedAcceleratorAbiVersion = 2;
constexpr int kExecutionPolicyStrictGpu = 0;
constexpr int kExecutionPolicyAllowBulkCpu = 1;
int g_last_backend = -1;
int g_execution_policy = kExecutionPolicyStrictGpu;
int g_test_force_cuda_failure = 0;
std::uint64_t g_bulk_cpu_call_count = 0u;
int g_cuda_health = -1;
int g_last_cuda_error = 0;
int g_last_cuda_stage = 0;

enum CudaFailureStage : int {
    kCudaStageNone = 0,
    kCudaStageDeviceDiscovery = 1,
    kCudaStageSelfTestLaunch = 2,
    kCudaStageSelfTestSynchronize = 3,
    kCudaStageR4PivotAllocation = 10,
    kCudaStageR4PivotUpload = 11,
    kCudaStageR4PivotLaunch = 12,
    kCudaStageR4PivotSynchronize = 13,
    kCudaStageR4PivotCountDownload = 14,
    kCudaStageR4PivotOutputDownload = 15,
    kCudaStageR4PivotCapacity = 16,
};

void record_cuda_failure(cudaError_t error, CudaFailureStage stage) {
    g_last_cuda_error = static_cast<int>(error);
    g_last_cuda_stage = static_cast<int>(stage);
}

void clear_cuda_failure() {
    g_last_cuda_error = 0;
    g_last_cuda_stage = kCudaStageNone;
}

bool bulk_cpu_fallback_allowed() {
    return g_execution_policy == kExecutionPolicyAllowBulkCpu;
}

__global__ void seed_accelerator_self_test_kernel() {}

bool cuda_runtime_operational() {
    if (g_test_force_cuda_failure != 0) {
        record_cuda_failure(cudaErrorUnknown, kCudaStageDeviceDiscovery);
        return false;
    }
    if (g_cuda_health >= 0) {
        return g_cuda_health == 1;
    }
    int device_count = 0;
    const cudaError_t discovery = cudaGetDeviceCount(&device_count);
    if (discovery != cudaSuccess || device_count <= 0) {
        record_cuda_failure(
            discovery != cudaSuccess ? discovery : cudaErrorNoDevice,
            kCudaStageDeviceDiscovery);
        g_cuda_health = 0;
        return false;
    }
    // A device count alone does not prove that this DLL contains executable
    // code for the installed GPU. Launching one kernel catches unsupported
    // cubins and PTX JIT/driver mismatches before product routing selects CUDA.
    cudaGetLastError();
    seed_accelerator_self_test_kernel<<<1, 1>>>();
    const cudaError_t launch = cudaGetLastError();
    if (launch != cudaSuccess) {
        record_cuda_failure(launch, kCudaStageSelfTestLaunch);
        g_cuda_health = 0;
        return false;
    }
    const cudaError_t synchronize = cudaDeviceSynchronize();
    if (synchronize != cudaSuccess) {
        record_cuda_failure(synchronize, kCudaStageSelfTestSynchronize);
        g_cuda_health = 0;
        return false;
    }
    clear_cuda_failure();
    g_cuda_health = 1;
    return true;
}

__host__ __device__ std::uint32_t lcg_step(std::uint32_t state) {
    return kLcgMultiplier * state + 1u;
}

__host__ __device__ bool is_natural_seed(std::uint32_t seed) {
    return (seed & 0xF0000000u) == 0u && (seed & 0xFFFFu) != 0u;
}

__host__ __device__ std::uint32_t derive_auxiliary_mode_seed(
    std::uint32_t displayed_seed) {
    return ((displayed_seed & kAuxiliaryModeSeedMaskLow) << 3u) |
        ((displayed_seed >> 4u) & kAuxiliaryModeSeedMaskHigh);
}

__host__ __device__ std::uint32_t derive_terrain_seed(
    std::uint32_t displayed_seed) {
    return ((displayed_seed >> 14u) & 0x3FFFu) |
        ((displayed_seed & 0x3FFFu) << 14u);
}

__host__ __device__ std::uint32_t random_index_from_u16(
    std::uint16_t value,
    std::uint32_t count) {
    return static_cast<std::uint32_t>(
        (static_cast<std::uint64_t>(value) * count) >> 16u);
}

__host__ __device__ int roll_10000_from_u16(std::uint16_t value) {
#if defined(__CUDA_ARCH__)
    const float unit = __fmul_rn(__uint2float_rn(value), 1.0f / 65536.0f);
    const float product = __fmul_rn(unit, 10000.0f);
    const int result = __float2int_rz(product);
#else
    // The game rounds both multiplications to float32 before truncation.
    // Volatile prevents the host compiler from contracting the operations.
    volatile float unit = static_cast<float>(value) * (1.0f / 65536.0f);
    volatile float product = unit * 10000.0f;
    const int result = static_cast<int>(product);
#endif
    return result < 9999 ? result : 9999;
}

__host__ __device__ std::uint32_t generate_terrain_row_index(
    std::uint32_t displayed_seed,
    int mode_threshold,
    const std::uint32_t* filtered_rows,
    std::uint32_t filtered_count,
    std::uint32_t terrain_row_count) {
    std::uint32_t mode_state = derive_auxiliary_mode_seed(displayed_seed);
    mode_state = lcg_step(mode_state);
    const int first_roll = roll_10000_from_u16(
        static_cast<std::uint16_t>(mode_state >> 16u));
    std::uint32_t branch_class = 2u;
    if (first_roll >= mode_threshold) {
        mode_state = lcg_step(mode_state);
        const std::uint32_t split = random_index_from_u16(
            static_cast<std::uint16_t>(mode_state >> 16u), 2u);
        branch_class = split == 0u ? 1u : 0u;
    }

    std::uint32_t terrain_state = lcg_step(derive_terrain_seed(displayed_seed));
    const std::uint16_t terrain_draw = static_cast<std::uint16_t>(
        terrain_state >> 16u);
    if (branch_class == 2u) {
        return random_index_from_u16(terrain_draw, terrain_row_count);
    }
    return filtered_rows[random_index_from_u16(terrain_draw, filtered_count)];
}

#include "native_enemy_matcher.cuh"

__global__ void collect_natural_pivot_seeds_kernel(
    const std::uint16_t* values,
    std::uint32_t value_count,
    std::uint64_t start_index,
    std::uint64_t item_count,
    std::uint16_t low16_stride,
    std::uint32_t draw_index,
    std::uint32_t* output_seeds,
    std::uint64_t* output_trials,
    unsigned long long* output_count,
    std::uint64_t output_capacity) {
    const std::uint64_t item_index =
        static_cast<std::uint64_t>(blockIdx.x) * blockDim.x + threadIdx.x;
    if (item_index >= item_count) {
        return;
    }
    const std::uint64_t flat_index = start_index + item_index;
    const std::uint64_t low_index = flat_index / value_count;
    const std::uint32_t bucket_index =
        static_cast<std::uint32_t>(flat_index % value_count);
    const std::uint16_t low16 = static_cast<std::uint16_t>(
        static_cast<std::uint32_t>(low_index) * low16_stride);
    const std::uint32_t rotation =
        static_cast<std::uint32_t>(low_index % value_count);
    const std::uint16_t high16 =
        values[(rotation + bucket_index) % value_count];
    const std::uint32_t state =
        (static_cast<std::uint32_t>(high16) << 16u) | low16;
    std::uint32_t seed = state;
    for (std::uint32_t draw = 0u; draw < draw_index; ++draw) {
        seed = kLcgInverse * (seed - 1u);
    }
    if (!is_natural_seed(seed)) {
        return;
    }
    const unsigned long long output_index = atomicAdd(output_count, 1ull);
    if (output_index < output_capacity) {
        output_seeds[output_index] = seed;
        output_trials[output_index] = flat_index + 1u;
    }
}

__global__ void generate_ng3_primary_ids_kernel(
    const std::uint32_t* seeds,
    std::uint64_t count,
    const std::uint32_t* normal_lookup,
    const std::uint32_t* promoted_lookup,
    const std::uint8_t* promotion_success_lookup,
    const std::uint8_t* random7_lookup,
    std::uint32_t* output_effect_ids) {
    const std::uint64_t index =
        static_cast<std::uint64_t>(blockIdx.x) * blockDim.x + threadIdx.x;
    if (index >= count) {
        return;
    }
    std::uint32_t state = lcg_step(seeds[index]);  // Grace draw.
    state = lcg_step(state);                       // Promotion trial.
    const bool promoted = promotion_success_lookup[state >> 16u] != 0u;
    bool primary_promoted = false;
    if (promoted) {
        std::uint8_t order[7] = {0, 1, 2, 3, 4, 5, 6};
        for (std::uint32_t position = 0u; position < 7u; ++position) {
            state = lcg_step(state);
            const std::uint8_t swap_index = random7_lookup[state >> 16u];
            const std::uint8_t temporary = order[position];
            order[position] = order[swap_index];
            order[swap_index] = temporary;
        }
        for (std::uint32_t position = 0u; position < 7u; ++position) {
            const std::uint8_t selected = order[position];
            if (selected > 0u && selected < 6u) {
                primary_promoted = selected == 1u;
                break;
            }
        }
    }
    state = lcg_step(state);  // Primary weighted lottery.
    const std::uint16_t lottery_u16 = static_cast<std::uint16_t>(state >> 16u);
    output_effect_ids[index] =
        primary_promoted ? promoted_lookup[lottery_u16] : normal_lookup[lottery_u16];
}

__global__ void generate_ng3_primary_ids_context_kernel(
    const std::uint32_t* seeds,
    std::uint64_t count,
    const std::uint32_t* normal_lookup,
    const std::uint32_t* promoted_lookup,
    const std::uint8_t* promotion_success_lookup,
    const std::uint8_t* random7_lookup,
    std::uint32_t pre_promotion_draws,
    std::uint8_t slot_limit,
    std::uint8_t excluded_slot_mask,
    std::uint8_t primary_source_index,
    std::uint32_t* output_effect_ids) {
    const std::uint64_t index =
        static_cast<std::uint64_t>(blockIdx.x) * blockDim.x + threadIdx.x;
    if (index >= count) {
        return;
    }
    std::uint32_t state = seeds[index];
    for (std::uint32_t draw = 0u; draw < pre_promotion_draws; ++draw) {
        state = lcg_step(state);
    }
    state = lcg_step(state);
    const bool promoted = promotion_success_lookup[state >> 16u] != 0u;
    bool primary_promoted = false;
    if (promoted) {
        std::uint8_t order[7] = {0, 1, 2, 3, 4, 5, 6};
        for (std::uint32_t position = 0u; position < 7u; ++position) {
            state = lcg_step(state);
            const std::uint8_t swap_index = random7_lookup[state >> 16u];
            const std::uint8_t temporary = order[position];
            order[position] = order[swap_index];
            order[swap_index] = temporary;
        }
        for (std::uint8_t selected : order) {
            if (selected >= slot_limit ||
                (excluded_slot_mask & (1u << selected)) != 0u) {
                continue;
            }
            primary_promoted = selected == primary_source_index;
            break;
        }
    }
    state = lcg_step(state);
    const std::uint16_t lottery_u16 = static_cast<std::uint16_t>(state >> 16u);
    output_effect_ids[index] =
        primary_promoted ? promoted_lookup[lottery_u16] : normal_lookup[lottery_u16];
}

__global__ void generate_ng3_r4_primary_ids_multi_kernel(
    const std::uint32_t* seeds,
    std::uint64_t count,
    const std::uint8_t* context_by_first_u16,
    const std::uint32_t* normal_lookups,
    const std::uint32_t* promoted_lookups,
    const std::uint8_t* promotion_success_lookup,
    const std::uint8_t* random7_lookup,
    std::uint32_t* output_effect_ids) {
    const std::uint64_t index =
        static_cast<std::uint64_t>(blockIdx.x) * blockDim.x + threadIdx.x;
    if (index >= count) {
        return;
    }
    std::uint32_t state = lcg_step(seeds[index]);
    const std::uint32_t context = context_by_first_u16[state >> 16u];
    state = lcg_step(state);
    const bool promoted = promotion_success_lookup[state >> 16u] != 0u;
    bool primary_promoted = false;
    if (promoted) {
        std::uint8_t order[7] = {0, 1, 2, 3, 4, 5, 6};
        for (std::uint32_t position = 0u; position < 7u; ++position) {
            state = lcg_step(state);
            const std::uint8_t swap_index = random7_lookup[state >> 16u];
            const std::uint8_t temporary = order[position];
            order[position] = order[swap_index];
            order[swap_index] = temporary;
        }
        for (std::uint8_t selected : order) {
            if (selected >= 5u || selected == 0u) {
                continue;
            }
            primary_promoted = selected == 1u;
            break;
        }
    }
    state = lcg_step(state);
    const std::uint32_t lookup_index = context * 65536u + (state >> 16u);
    output_effect_ids[index] = primary_promoted
        ? promoted_lookups[lookup_index]
        : normal_lookups[lookup_index];
}

__global__ void collect_ng3_r4_primary_pivot_seeds_kernel(
    const std::uint16_t* values,
    std::uint32_t value_count,
    std::uint64_t start_index,
    std::uint64_t item_count,
    std::uint16_t low16_stride,
    const std::uint32_t* allowed_effect_ids,
    std::uint32_t allowed_effect_count,
    const std::uint8_t* context_by_first_u16,
    const std::uint32_t* normal_lookups,
    const std::uint32_t* promoted_lookups,
    const std::uint8_t* promotion_success_lookup,
    const std::uint8_t* random7_lookup,
    std::uint32_t* output_seeds,
    std::uint64_t* output_trials,
    unsigned long long* output_count,
    std::uint64_t output_capacity) {
    const std::uint64_t item_index =
        static_cast<std::uint64_t>(blockIdx.x) * blockDim.x + threadIdx.x;
    if (item_index >= item_count) {
        return;
    }
    const std::uint64_t flat_index = start_index + item_index;
    const std::uint64_t low_index = flat_index / value_count;
    const std::uint32_t bucket_index =
        static_cast<std::uint32_t>(flat_index % value_count);
    const std::uint16_t low16 = static_cast<std::uint16_t>(
        static_cast<std::uint32_t>(low_index) * low16_stride);
    const std::uint32_t rotation =
        static_cast<std::uint32_t>(low_index % value_count);
    const std::uint16_t high16 = values[(rotation + bucket_index) % value_count];
    const std::uint32_t pivot_state =
        (static_cast<std::uint32_t>(high16) << 16u) | low16;
    const std::uint32_t seed = kLcgInverse * (pivot_state - 1u);
    if (!is_natural_seed(seed)) {
        return;
    }

    std::uint32_t state = lcg_step(seed);
    const std::uint32_t context = context_by_first_u16[state >> 16u];
    state = lcg_step(state);
    const bool promoted = promotion_success_lookup[state >> 16u] != 0u;
    bool primary_promoted = false;
    if (promoted) {
        std::uint8_t order[7] = {0, 1, 2, 3, 4, 5, 6};
        for (std::uint32_t position = 0u; position < 7u; ++position) {
            state = lcg_step(state);
            const std::uint8_t swap_index = random7_lookup[state >> 16u];
            const std::uint8_t temporary = order[position];
            order[position] = order[swap_index];
            order[swap_index] = temporary;
        }
        for (std::uint8_t selected : order) {
            if (selected >= 5u || selected == 0u) {
                continue;
            }
            primary_promoted = selected == 1u;
            break;
        }
    }
    state = lcg_step(state);
    const std::uint32_t lookup_index = context * 65536u + (state >> 16u);
    const std::uint32_t effect_id = primary_promoted
        ? promoted_lookups[lookup_index]
        : normal_lookups[lookup_index];
    bool matches = false;
    for (std::uint32_t index = 0u; index < allowed_effect_count; ++index) {
        if (effect_id == allowed_effect_ids[index]) {
            matches = true;
            break;
        }
    }
    if (!matches) {
        return;
    }
    const unsigned long long output_index = atomicAdd(output_count, 1ull);
    if (output_index < output_capacity) {
        output_seeds[output_index] = seed;
        output_trials[output_index] = flat_index + 1u;
    }
}

__global__ void generate_terrain_row_indices_kernel(
    const std::uint32_t* seeds,
    std::uint64_t count,
    int mode_threshold,
    const std::uint32_t* filtered_rows,
    std::uint32_t filtered_count,
    std::uint32_t terrain_row_count,
    std::uint32_t* output_rows) {
    const std::uint64_t index =
        static_cast<std::uint64_t>(blockIdx.x) * blockDim.x + threadIdx.x;
    if (index >= count) {
        return;
    }
    output_rows[index] = generate_terrain_row_index(
        seeds[index],
        mode_threshold,
        filtered_rows,
        filtered_count,
        terrain_row_count);
}

__global__ void match_enemy_constraints_kernel(
    const std::uint32_t* seeds,
    const std::uint32_t* terrain_rows,
    std::uint64_t count,
    std::uint8_t playthrough,
    int mode_threshold,
    const int* descriptor_thresholds,
    int selector_threshold,
    int role_five_threshold,
    std::uint8_t selector_value,
    const EnemyCandidateInput* enemy_rows,
    std::uint32_t enemy_row_count,
    const EnemyTerrainInput* terrains,
    std::uint32_t terrain_count,
    const EnemyContextInput* contexts,
    std::uint32_t context_count,
    const std::uint32_t* criterion_keys,
    const std::uint16_t* group_offsets,
    std::uint32_t group_count,
    std::uint32_t* output_masks) {
    const std::uint64_t index =
        static_cast<std::uint64_t>(blockIdx.x) * blockDim.x + threadIdx.x;
    if (index >= count) {
        return;
    }
    std::uint32_t observed_mask = 0u;
    native_enemy_matcher::match_enemy_constraints_for_seed(
        seeds[index],
        terrain_rows[index],
        playthrough,
        mode_threshold,
        descriptor_thresholds,
        selector_threshold,
        role_five_threshold,
        selector_value,
        enemy_rows,
        enemy_row_count,
        terrains,
        terrain_count,
        contexts,
        context_count,
        criterion_keys,
        group_offsets,
        group_count,
        &observed_mask);
    output_masks[index] = observed_mask;
}

__host__ __device__ bool special_rule_conflicts(
    const SpecialRuleInput& current,
    const SpecialRuleInput& previous) {
    const std::uint16_t current_identities[2] = {
        current.conflict_identity_0,
        current.conflict_identity_1,
    };
    const std::uint16_t previous_identities[2] = {
        previous.conflict_identity_0,
        previous.conflict_identity_1,
    };
    for (std::uint32_t current_index = 0u; current_index < 2u; ++current_index) {
        if ((current.active_conflict_mask & (1u << current_index)) == 0u) {
            continue;
        }
        const std::uint16_t identity = current_identities[current_index];
        if (identity == 0xFFFFu) {
            continue;
        }
        for (std::uint32_t previous_index = 0u; previous_index < 2u;
             ++previous_index) {
            if (identity == previous_identities[previous_index]) {
                return true;
            }
        }
    }
    return false;
}

__host__ __device__ void mark_special_rule_constraints(
    std::uint16_t key,
    const std::uint16_t* criterion_keys,
    const std::uint16_t* group_offsets,
    std::uint32_t group_count,
    std::uint32_t& matched_mask) {
    for (std::uint32_t group = 0u; group < group_count; ++group) {
        if ((matched_mask & (1u << group)) != 0u) {
            continue;
        }
        for (std::uint32_t index = group_offsets[group];
             index < group_offsets[group + 1u]; ++index) {
            if (criterion_keys[index] == key) {
                matched_mask |= 1u << group;
                break;
            }
        }
    }
}

__host__ __device__ std::uint32_t match_special_rules_for_seed(
    std::uint32_t displayed_seed,
    std::uint32_t scratch_mask,
    const SpecialRuleInput* rows,
    std::uint32_t row_count,
    const std::uint16_t* criterion_keys,
    const std::uint16_t* group_offsets,
    std::uint32_t group_count) {
    std::uint32_t state = displayed_seed & 0x0FFFFFFFu;
    state = lcg_step(state);
    const int target_budget = static_cast<int>(
        random_index_from_u16(static_cast<std::uint16_t>(state >> 16u), 5u)) + 1;
    float remaining = static_cast<float>(target_budget);
    const float original_budget = remaining;
    std::uint16_t selected_keys[3] = {};
    std::uint16_t selected_rows[3] = {};
    std::uint32_t selected_count = 0u;
    bool zero_selected = false;
    float third_slot_best_abs = 0.0f;
    std::uint32_t matched_mask = 0u;

    for (std::uint32_t attempt = 0u; attempt < 3u; ++attempt) {
        std::uint16_t total_weight = 0u;
        for (std::uint32_t index = 0u; index < row_count; ++index) {
            const SpecialRuleInput& row = rows[index];
            if (row.weight == 0u ||
                (row.scratch_bit < 32u &&
                 (scratch_mask & (1u << row.scratch_bit)) != 0u)) {
                continue;
            }
            bool accepted = true;
            if (selected_count != 0u) {
                if (row.key == 0u) {
                    accepted = !zero_selected;
                } else {
                    for (std::uint32_t selected = 0u;
                         selected < selected_count; ++selected) {
                        if (row.key == selected_keys[selected] ||
                            special_rule_conflicts(row, rows[selected_rows[selected]])) {
                            accepted = false;
                            break;
                        }
                    }
                }
            }
            if (!accepted) {
                continue;
            }
            if (selected_count == 1u) {
                const float accumulated_delta = remaining - original_budget;
                if ((accumulated_delta < 0.0f && row.cost >= 0.0f) ||
                    (accumulated_delta > 0.0f && row.cost <= 0.0f)) {
                    continue;
                }
            } else if (selected_count == 2u) {
                if ((remaining < 0.0f && row.cost > 0.0f) ||
                    (remaining > 0.0f && row.cost < 0.0f)) {
                    continue;
                }
                const float absolute_cost = row.cost < 0.0f ? -row.cost : row.cost;
                const float absolute_remaining =
                    remaining < 0.0f ? -remaining : remaining;
                if (absolute_cost > absolute_remaining ||
                    absolute_cost < third_slot_best_abs) {
                    continue;
                }
                if (absolute_cost > third_slot_best_abs) {
                    total_weight = 0u;
                    third_slot_best_abs = absolute_cost;
                }
            }
            total_weight = static_cast<std::uint16_t>(
                total_weight + row.weight);
        }
        if (total_weight == 0u) {
            break;
        }

        state = lcg_step(state);
        std::uint32_t ticket = random_index_from_u16(
            static_cast<std::uint16_t>(state >> 16u), total_weight);
        int chosen_index = -1;
        for (std::uint32_t index = 0u; index < row_count; ++index) {
            const SpecialRuleInput& row = rows[index];
            if (row.weight == 0u ||
                (row.scratch_bit < 32u &&
                 (scratch_mask & (1u << row.scratch_bit)) != 0u)) {
                continue;
            }
            bool accepted = true;
            if (selected_count != 0u) {
                if (row.key == 0u) {
                    accepted = !zero_selected;
                } else {
                    for (std::uint32_t selected = 0u;
                         selected < selected_count; ++selected) {
                        if (row.key == selected_keys[selected] ||
                            special_rule_conflicts(row, rows[selected_rows[selected]])) {
                            accepted = false;
                            break;
                        }
                    }
                }
            }
            if (!accepted) {
                continue;
            }
            if (selected_count == 1u) {
                const float accumulated_delta = remaining - original_budget;
                if ((accumulated_delta < 0.0f && row.cost >= 0.0f) ||
                    (accumulated_delta > 0.0f && row.cost <= 0.0f)) {
                    continue;
                }
            } else if (selected_count == 2u) {
                if ((remaining < 0.0f && row.cost > 0.0f) ||
                    (remaining > 0.0f && row.cost < 0.0f)) {
                    continue;
                }
                const float absolute_cost = row.cost < 0.0f ? -row.cost : row.cost;
                const float absolute_remaining =
                    remaining < 0.0f ? -remaining : remaining;
                if (absolute_cost > absolute_remaining ||
                    absolute_cost != third_slot_best_abs) {
                    continue;
                }
            }
            if (ticket < row.weight) {
                chosen_index = static_cast<int>(index);
                break;
            }
            ticket -= row.weight;
        }
        if (chosen_index < 0) {
            break;
        }
        const SpecialRuleInput& chosen = rows[chosen_index];
        selected_keys[selected_count] = chosen.key;
        selected_rows[selected_count] = static_cast<std::uint16_t>(chosen_index);
        ++selected_count;
        if (chosen.key == 0u) {
            zero_selected = true;
        } else {
            mark_special_rule_constraints(
                chosen.key,
                criterion_keys,
                group_offsets,
                group_count,
                matched_mask);
        }
        remaining = remaining - chosen.cost;
        if (remaining == 0.0f) {
            break;
        }
    }
    return matched_mask;
}

__global__ void match_special_rule_constraints_kernel(
    const std::uint32_t* seeds,
    const std::uint32_t* scratch_masks,
    std::uint64_t count,
    const SpecialRuleInput* rows,
    std::uint32_t row_count,
    const std::uint16_t* criterion_keys,
    const std::uint16_t* group_offsets,
    std::uint32_t group_count,
    std::uint32_t* output_masks) {
    const std::uint64_t index =
        static_cast<std::uint64_t>(blockIdx.x) * blockDim.x + threadIdx.x;
    if (index >= count) {
        return;
    }
    output_masks[index] = match_special_rules_for_seed(
        seeds[index],
        scratch_masks[index],
        rows,
        row_count,
        criterion_keys,
        group_offsets,
        group_count);
}

std::uint64_t collect_on_cpu(
    const std::uint16_t* values,
    std::uint32_t value_count,
    std::uint64_t start_index,
    std::uint64_t stop_index,
    std::uint16_t low16_stride,
    std::uint32_t draw_index,
    std::uint32_t* output_seeds,
    std::uint64_t* output_trials,
    std::uint64_t output_capacity) {
    std::uint64_t output_count = 0u;
    for (std::uint64_t flat_index = start_index; flat_index < stop_index;
         ++flat_index) {
        const std::uint64_t low_index = flat_index / value_count;
        const std::uint32_t bucket_index =
            static_cast<std::uint32_t>(flat_index % value_count);
        const std::uint16_t low16 = static_cast<std::uint16_t>(
            static_cast<std::uint32_t>(low_index) * low16_stride);
        const std::uint32_t rotation =
            static_cast<std::uint32_t>(low_index % value_count);
        const std::uint16_t high16 =
            values[(rotation + bucket_index) % value_count];
        const std::uint32_t state =
            (static_cast<std::uint32_t>(high16) << 16u) | low16;
        std::uint32_t seed = state;
        for (std::uint32_t draw = 0u; draw < draw_index; ++draw) {
            seed = kLcgInverse * (seed - 1u);
        }
        if (!is_natural_seed(seed)) {
            continue;
        }
        if (output_count >= output_capacity || output_seeds == nullptr ||
            output_trials == nullptr) {
            return UINT64_MAX;
        }
        output_seeds[output_count] = seed;
        output_trials[output_count] = flat_index + 1u;
        ++output_count;
    }
    return output_count;
}

std::uint64_t collect_on_cuda(
    const std::uint16_t* values,
    std::uint32_t value_count,
    std::uint64_t start_index,
    std::uint64_t stop_index,
    std::uint16_t low16_stride,
    std::uint32_t draw_index,
    std::uint32_t* output_seeds,
    std::uint64_t* output_trials,
    std::uint64_t output_capacity) {
    const std::uint64_t item_count = stop_index - start_index;
    std::uint16_t* device_values = nullptr;
    std::uint32_t* device_seeds = nullptr;
    std::uint64_t* device_trials = nullptr;
    unsigned long long* device_count = nullptr;
    auto cleanup = [&]() {
        cudaFree(device_values);
        cudaFree(device_seeds);
        cudaFree(device_trials);
        cudaFree(device_count);
    };
    if (cudaMalloc(&device_values, value_count * sizeof(std::uint16_t)) != cudaSuccess ||
        cudaMalloc(&device_seeds, output_capacity * sizeof(std::uint32_t)) != cudaSuccess ||
        cudaMalloc(&device_trials, output_capacity * sizeof(std::uint64_t)) != cudaSuccess ||
        cudaMalloc(&device_count, sizeof(unsigned long long)) != cudaSuccess) {
        cleanup();
        return UINT64_MAX;
    }
    unsigned long long zero = 0u;
    if (cudaMemcpy(
            device_values,
            values,
            value_count * sizeof(std::uint16_t),
            cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(device_count, &zero, sizeof(zero), cudaMemcpyHostToDevice) != cudaSuccess) {
        cleanup();
        return UINT64_MAX;
    }
    constexpr std::uint32_t threads = 256u;
    const std::uint32_t blocks = static_cast<std::uint32_t>(
        (item_count + threads - 1u) / threads);
    collect_natural_pivot_seeds_kernel<<<blocks, threads>>>(
        device_values,
        value_count,
        start_index,
        item_count,
        low16_stride,
        draw_index,
        device_seeds,
        device_trials,
        device_count,
        output_capacity);
    unsigned long long count = 0u;
    if (cudaGetLastError() != cudaSuccess || cudaDeviceSynchronize() != cudaSuccess ||
        cudaMemcpy(&count, device_count, sizeof(count), cudaMemcpyDeviceToHost) != cudaSuccess ||
        count > output_capacity ||
        cudaMemcpy(
            output_seeds,
            device_seeds,
            count * sizeof(std::uint32_t),
            cudaMemcpyDeviceToHost) != cudaSuccess ||
        cudaMemcpy(
            output_trials,
            device_trials,
            count * sizeof(std::uint64_t),
            cudaMemcpyDeviceToHost) != cudaSuccess) {
        cleanup();
        return UINT64_MAX;
    }
    cleanup();
    return static_cast<std::uint64_t>(count);
}

bool generate_primary_ids_on_cuda(
    const std::uint32_t* seeds,
    std::uint64_t count,
    const std::uint32_t* normal_lookup,
    const std::uint32_t* promoted_lookup,
    const std::uint8_t* promotion_success_lookup,
    const std::uint8_t* random7_lookup,
    std::uint32_t* output_effect_ids) {
    std::uint32_t* device_seeds = nullptr;
    std::uint32_t* device_normal = nullptr;
    std::uint32_t* device_promoted = nullptr;
    std::uint8_t* device_promotion = nullptr;
    std::uint8_t* device_random7 = nullptr;
    std::uint32_t* device_output = nullptr;
    auto cleanup = [&]() {
        cudaFree(device_seeds);
        cudaFree(device_normal);
        cudaFree(device_promoted);
        cudaFree(device_promotion);
        cudaFree(device_random7);
        cudaFree(device_output);
    };
    constexpr std::size_t u16_count = 65536u;
    if (cudaMalloc(&device_seeds, count * sizeof(std::uint32_t)) != cudaSuccess ||
        cudaMalloc(&device_normal, u16_count * sizeof(std::uint32_t)) != cudaSuccess ||
        cudaMalloc(&device_promoted, u16_count * sizeof(std::uint32_t)) != cudaSuccess ||
        cudaMalloc(&device_promotion, u16_count * sizeof(std::uint8_t)) != cudaSuccess ||
        cudaMalloc(&device_random7, u16_count * sizeof(std::uint8_t)) != cudaSuccess ||
        cudaMalloc(&device_output, count * sizeof(std::uint32_t)) != cudaSuccess) {
        cleanup();
        return false;
    }
    if (cudaMemcpy(device_seeds, seeds, count * sizeof(std::uint32_t), cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(device_normal, normal_lookup, u16_count * sizeof(std::uint32_t), cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(device_promoted, promoted_lookup, u16_count * sizeof(std::uint32_t), cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(device_promotion, promotion_success_lookup, u16_count, cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(device_random7, random7_lookup, u16_count, cudaMemcpyHostToDevice) != cudaSuccess) {
        cleanup();
        return false;
    }
    constexpr std::uint32_t threads = 256u;
    const std::uint32_t blocks = static_cast<std::uint32_t>((count + threads - 1u) / threads);
    generate_ng3_primary_ids_kernel<<<blocks, threads>>>(
        device_seeds,
        count,
        device_normal,
        device_promoted,
        device_promotion,
        device_random7,
        device_output);
    const bool success =
        cudaGetLastError() == cudaSuccess &&
        cudaDeviceSynchronize() == cudaSuccess &&
        cudaMemcpy(
            output_effect_ids,
            device_output,
            count * sizeof(std::uint32_t),
            cudaMemcpyDeviceToHost) == cudaSuccess;
    cleanup();
    return success;
}

bool generate_primary_ids_context_on_cuda(
    const std::uint32_t* seeds,
    std::uint64_t count,
    const std::uint32_t* normal_lookup,
    const std::uint32_t* promoted_lookup,
    const std::uint8_t* promotion_success_lookup,
    const std::uint8_t* random7_lookup,
    std::uint32_t pre_promotion_draws,
    std::uint8_t slot_limit,
    std::uint8_t excluded_slot_mask,
    std::uint8_t primary_source_index,
    std::uint32_t* output_effect_ids) {
    std::uint32_t* device_seeds = nullptr;
    std::uint32_t* device_normal = nullptr;
    std::uint32_t* device_promoted = nullptr;
    std::uint8_t* device_promotion = nullptr;
    std::uint8_t* device_random7 = nullptr;
    std::uint32_t* device_output = nullptr;
    auto cleanup = [&]() {
        cudaFree(device_seeds);
        cudaFree(device_normal);
        cudaFree(device_promoted);
        cudaFree(device_promotion);
        cudaFree(device_random7);
        cudaFree(device_output);
    };
    constexpr std::size_t u16_count = 65536u;
    if (cudaMalloc(&device_seeds, count * sizeof(std::uint32_t)) != cudaSuccess ||
        cudaMalloc(&device_normal, u16_count * sizeof(std::uint32_t)) != cudaSuccess ||
        cudaMalloc(&device_promoted, u16_count * sizeof(std::uint32_t)) != cudaSuccess ||
        cudaMalloc(&device_promotion, u16_count * sizeof(std::uint8_t)) != cudaSuccess ||
        cudaMalloc(&device_random7, u16_count * sizeof(std::uint8_t)) != cudaSuccess ||
        cudaMalloc(&device_output, count * sizeof(std::uint32_t)) != cudaSuccess) {
        cleanup();
        return false;
    }
    if (cudaMemcpy(device_seeds, seeds, count * sizeof(std::uint32_t), cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(device_normal, normal_lookup, u16_count * sizeof(std::uint32_t), cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(device_promoted, promoted_lookup, u16_count * sizeof(std::uint32_t), cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(device_promotion, promotion_success_lookup, u16_count, cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(device_random7, random7_lookup, u16_count, cudaMemcpyHostToDevice) != cudaSuccess) {
        cleanup();
        return false;
    }
    constexpr std::uint32_t threads = 256u;
    const std::uint32_t blocks = static_cast<std::uint32_t>((count + threads - 1u) / threads);
    generate_ng3_primary_ids_context_kernel<<<blocks, threads>>>(
        device_seeds,
        count,
        device_normal,
        device_promoted,
        device_promotion,
        device_random7,
        pre_promotion_draws,
        slot_limit,
        excluded_slot_mask,
        primary_source_index,
        device_output);
    const bool success =
        cudaGetLastError() == cudaSuccess &&
        cudaDeviceSynchronize() == cudaSuccess &&
        cudaMemcpy(
            output_effect_ids,
            device_output,
            count * sizeof(std::uint32_t),
            cudaMemcpyDeviceToHost) == cudaSuccess;
    cleanup();
    return success;
}

bool generate_r4_primary_ids_multi_on_cuda(
    const std::uint32_t* seeds,
    std::uint64_t count,
    const std::uint8_t* context_by_first_u16,
    std::uint32_t context_count,
    const std::uint32_t* normal_lookups,
    const std::uint32_t* promoted_lookups,
    const std::uint8_t* promotion_success_lookup,
    const std::uint8_t* random7_lookup,
    std::uint32_t* output_effect_ids) {
    std::uint32_t* device_seeds = nullptr;
    std::uint8_t* device_contexts = nullptr;
    std::uint32_t* device_normal = nullptr;
    std::uint32_t* device_promoted = nullptr;
    std::uint8_t* device_promotion = nullptr;
    std::uint8_t* device_random7 = nullptr;
    std::uint32_t* device_output = nullptr;
    auto cleanup = [&]() {
        cudaFree(device_seeds);
        cudaFree(device_contexts);
        cudaFree(device_normal);
        cudaFree(device_promoted);
        cudaFree(device_promotion);
        cudaFree(device_random7);
        cudaFree(device_output);
    };
    constexpr std::size_t u16_count = 65536u;
    const std::size_t matrix_count =
        static_cast<std::size_t>(context_count) * u16_count;
    if (cudaMalloc(&device_seeds, count * sizeof(std::uint32_t)) != cudaSuccess ||
        cudaMalloc(&device_contexts, u16_count) != cudaSuccess ||
        cudaMalloc(&device_normal, matrix_count * sizeof(std::uint32_t)) != cudaSuccess ||
        cudaMalloc(&device_promoted, matrix_count * sizeof(std::uint32_t)) != cudaSuccess ||
        cudaMalloc(&device_promotion, u16_count) != cudaSuccess ||
        cudaMalloc(&device_random7, u16_count) != cudaSuccess ||
        cudaMalloc(&device_output, count * sizeof(std::uint32_t)) != cudaSuccess) {
        cleanup();
        return false;
    }
    if (cudaMemcpy(device_seeds, seeds, count * sizeof(std::uint32_t), cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(device_contexts, context_by_first_u16, u16_count, cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(device_normal, normal_lookups, matrix_count * sizeof(std::uint32_t), cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(device_promoted, promoted_lookups, matrix_count * sizeof(std::uint32_t), cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(device_promotion, promotion_success_lookup, u16_count, cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(device_random7, random7_lookup, u16_count, cudaMemcpyHostToDevice) != cudaSuccess) {
        cleanup();
        return false;
    }
    constexpr std::uint32_t threads = 256u;
    const std::uint32_t blocks = static_cast<std::uint32_t>(
        (count + threads - 1u) / threads);
    generate_ng3_r4_primary_ids_multi_kernel<<<blocks, threads>>>(
        device_seeds,
        count,
        device_contexts,
        device_normal,
        device_promoted,
        device_promotion,
        device_random7,
        device_output);
    const bool success =
        cudaGetLastError() == cudaSuccess &&
        cudaDeviceSynchronize() == cudaSuccess &&
        cudaMemcpy(
            output_effect_ids,
            device_output,
            count * sizeof(std::uint32_t),
            cudaMemcpyDeviceToHost) == cudaSuccess;
    cleanup();
    return success;
}

std::uint64_t collect_r4_primary_pivot_seeds_on_cuda(
    const std::uint16_t* values,
    std::uint32_t value_count,
    std::uint64_t start_index,
    std::uint64_t stop_index,
    std::uint16_t low16_stride,
    const std::uint32_t* allowed_effect_ids,
    std::uint32_t allowed_effect_count,
    const std::uint8_t* context_by_first_u16,
    std::uint32_t context_count,
    const std::uint32_t* normal_lookups,
    const std::uint32_t* promoted_lookups,
    const std::uint8_t* promotion_success_lookup,
    const std::uint8_t* random7_lookup,
    std::uint32_t* output_seeds,
    std::uint64_t* output_trials,
    std::uint64_t output_capacity) {
    const std::uint64_t item_count = stop_index - start_index;
    std::uint16_t* device_values = nullptr;
    std::uint32_t* device_allowed = nullptr;
    std::uint8_t* device_contexts = nullptr;
    std::uint32_t* device_normal = nullptr;
    std::uint32_t* device_promoted = nullptr;
    std::uint8_t* device_promotion = nullptr;
    std::uint8_t* device_random7 = nullptr;
    std::uint32_t* device_seeds = nullptr;
    std::uint64_t* device_trials = nullptr;
    unsigned long long* device_count = nullptr;
    auto cleanup = [&]() {
        cudaFree(device_values);
        cudaFree(device_allowed);
        cudaFree(device_contexts);
        cudaFree(device_normal);
        cudaFree(device_promoted);
        cudaFree(device_promotion);
        cudaFree(device_random7);
        cudaFree(device_seeds);
        cudaFree(device_trials);
        cudaFree(device_count);
    };
    constexpr std::size_t u16_count = 65536u;
    const std::size_t matrix_count =
        static_cast<std::size_t>(context_count) * u16_count;
    cudaError_t cuda_error = cudaMalloc(
        &device_values, value_count * sizeof(std::uint16_t));
    if (cuda_error == cudaSuccess) {
        cuda_error = cudaMalloc(
            &device_allowed,
            allowed_effect_count * sizeof(std::uint32_t));
    }
    if (cuda_error == cudaSuccess) {
        cuda_error = cudaMalloc(&device_contexts, u16_count);
    }
    if (cuda_error == cudaSuccess) {
        cuda_error = cudaMalloc(
            &device_normal, matrix_count * sizeof(std::uint32_t));
    }
    if (cuda_error == cudaSuccess) {
        cuda_error = cudaMalloc(
            &device_promoted, matrix_count * sizeof(std::uint32_t));
    }
    if (cuda_error == cudaSuccess) {
        cuda_error = cudaMalloc(&device_promotion, u16_count);
    }
    if (cuda_error == cudaSuccess) {
        cuda_error = cudaMalloc(&device_random7, u16_count);
    }
    if (cuda_error == cudaSuccess) {
        cuda_error = cudaMalloc(
            &device_seeds, output_capacity * sizeof(std::uint32_t));
    }
    if (cuda_error == cudaSuccess) {
        cuda_error = cudaMalloc(
            &device_trials, output_capacity * sizeof(std::uint64_t));
    }
    if (cuda_error == cudaSuccess) {
        cuda_error = cudaMalloc(&device_count, sizeof(unsigned long long));
    }
    if (cuda_error != cudaSuccess) {
        record_cuda_failure(cuda_error, kCudaStageR4PivotAllocation);
        cleanup();
        return UINT64_MAX;
    }
    cuda_error = cudaMemcpy(
        device_values,
        values,
        value_count * sizeof(std::uint16_t),
        cudaMemcpyHostToDevice);
    if (cuda_error == cudaSuccess) {
        cuda_error = cudaMemcpy(
            device_allowed,
            allowed_effect_ids,
            allowed_effect_count * sizeof(std::uint32_t),
            cudaMemcpyHostToDevice);
    }
    if (cuda_error == cudaSuccess) {
        cuda_error = cudaMemcpy(
            device_contexts,
            context_by_first_u16,
            u16_count,
            cudaMemcpyHostToDevice);
    }
    if (cuda_error == cudaSuccess) {
        cuda_error = cudaMemcpy(
            device_normal,
            normal_lookups,
            matrix_count * sizeof(std::uint32_t),
            cudaMemcpyHostToDevice);
    }
    if (cuda_error == cudaSuccess) {
        cuda_error = cudaMemcpy(
            device_promoted,
            promoted_lookups,
            matrix_count * sizeof(std::uint32_t),
            cudaMemcpyHostToDevice);
    }
    if (cuda_error == cudaSuccess) {
        cuda_error = cudaMemcpy(
            device_promotion,
            promotion_success_lookup,
            u16_count,
            cudaMemcpyHostToDevice);
    }
    if (cuda_error == cudaSuccess) {
        cuda_error = cudaMemcpy(
            device_random7,
            random7_lookup,
            u16_count,
            cudaMemcpyHostToDevice);
    }
    if (cuda_error == cudaSuccess) {
        cuda_error = cudaMemset(device_count, 0, sizeof(unsigned long long));
    }
    if (cuda_error != cudaSuccess) {
        record_cuda_failure(cuda_error, kCudaStageR4PivotUpload);
        cleanup();
        return UINT64_MAX;
    }
    constexpr std::uint32_t threads = 256u;
    const std::uint32_t blocks = static_cast<std::uint32_t>(
        (item_count + threads - 1u) / threads);
    collect_ng3_r4_primary_pivot_seeds_kernel<<<blocks, threads>>>(
        device_values,
        value_count,
        start_index,
        item_count,
        low16_stride,
        device_allowed,
        allowed_effect_count,
        device_contexts,
        device_normal,
        device_promoted,
        device_promotion,
        device_random7,
        device_seeds,
        device_trials,
        device_count,
        output_capacity);
    cuda_error = cudaGetLastError();
    if (cuda_error != cudaSuccess) {
        record_cuda_failure(cuda_error, kCudaStageR4PivotLaunch);
        cleanup();
        return UINT64_MAX;
    }
    cuda_error = cudaDeviceSynchronize();
    if (cuda_error != cudaSuccess) {
        record_cuda_failure(cuda_error, kCudaStageR4PivotSynchronize);
        cleanup();
        return UINT64_MAX;
    }
    unsigned long long count = 0u;
    cuda_error = cudaMemcpy(
        &count, device_count, sizeof(count), cudaMemcpyDeviceToHost);
    if (cuda_error != cudaSuccess) {
        record_cuda_failure(cuda_error, kCudaStageR4PivotCountDownload);
        cleanup();
        return UINT64_MAX;
    }
    if (count > output_capacity) {
        g_last_cuda_error = -1;
        g_last_cuda_stage = kCudaStageR4PivotCapacity;
        cleanup();
        return UINT64_MAX;
    }
    cuda_error = cudaMemcpy(
        output_seeds,
        device_seeds,
        count * sizeof(std::uint32_t),
        cudaMemcpyDeviceToHost);
    if (cuda_error == cudaSuccess) {
        cuda_error = cudaMemcpy(
            output_trials,
            device_trials,
            count * sizeof(std::uint64_t),
            cudaMemcpyDeviceToHost);
    }
    if (cuda_error != cudaSuccess) {
        record_cuda_failure(cuda_error, kCudaStageR4PivotOutputDownload);
        cleanup();
        return UINT64_MAX;
    }
    clear_cuda_failure();
    cleanup();
    return static_cast<std::uint64_t>(count);
}

bool generate_terrain_rows_on_cuda(
    const std::uint32_t* seeds,
    std::uint64_t count,
    int mode_threshold,
    const std::uint32_t* filtered_rows,
    std::uint32_t filtered_count,
    std::uint32_t terrain_row_count,
    std::uint32_t* output_rows) {
    std::uint32_t* device_seeds = nullptr;
    std::uint32_t* device_filtered_rows = nullptr;
    std::uint32_t* device_output = nullptr;
    auto cleanup = [&]() {
        cudaFree(device_seeds);
        cudaFree(device_filtered_rows);
        cudaFree(device_output);
    };
    if (cudaMalloc(&device_seeds, count * sizeof(std::uint32_t)) != cudaSuccess ||
        cudaMalloc(
            &device_filtered_rows,
            filtered_count * sizeof(std::uint32_t)) != cudaSuccess ||
        cudaMalloc(&device_output, count * sizeof(std::uint32_t)) != cudaSuccess) {
        cleanup();
        return false;
    }
    if (cudaMemcpy(
            device_seeds,
            seeds,
            count * sizeof(std::uint32_t),
            cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(
            device_filtered_rows,
            filtered_rows,
            filtered_count * sizeof(std::uint32_t),
            cudaMemcpyHostToDevice) != cudaSuccess) {
        cleanup();
        return false;
    }
    constexpr std::uint32_t threads = 256u;
    const std::uint32_t blocks = static_cast<std::uint32_t>(
        (count + threads - 1u) / threads);
    generate_terrain_row_indices_kernel<<<blocks, threads>>>(
        device_seeds,
        count,
        mode_threshold,
        device_filtered_rows,
        filtered_count,
        terrain_row_count,
        device_output);
    const bool success =
        cudaGetLastError() == cudaSuccess &&
        cudaDeviceSynchronize() == cudaSuccess &&
        cudaMemcpy(
            output_rows,
            device_output,
            count * sizeof(std::uint32_t),
            cudaMemcpyDeviceToHost) == cudaSuccess;
    cleanup();
    return success;
}

bool match_enemy_constraints_on_cuda(
    const std::uint32_t* seeds,
    const std::uint32_t* terrain_rows,
    std::uint64_t count,
    std::uint8_t playthrough,
    int mode_threshold,
    const int* descriptor_thresholds,
    int selector_threshold,
    int role_five_threshold,
    std::uint8_t selector_value,
    const EnemyCandidateInput* enemy_rows,
    std::uint32_t enemy_row_count,
    const EnemyTerrainInput* terrains,
    std::uint32_t terrain_count,
    const EnemyContextInput* contexts,
    std::uint32_t context_count,
    const std::uint32_t* criterion_keys,
    std::uint32_t criterion_key_count,
    const std::uint16_t* group_offsets,
    std::uint32_t group_count,
    std::uint32_t* output_masks) {
    std::uint32_t* device_seeds = nullptr;
    std::uint32_t* device_terrain_rows = nullptr;
    int* device_descriptor_thresholds = nullptr;
    EnemyCandidateInput* device_enemy_rows = nullptr;
    EnemyTerrainInput* device_terrains = nullptr;
    EnemyContextInput* device_contexts = nullptr;
    std::uint32_t* device_criterion_keys = nullptr;
    std::uint16_t* device_group_offsets = nullptr;
    std::uint32_t* device_output = nullptr;
    auto cleanup = [&]() {
        cudaFree(device_seeds);
        cudaFree(device_terrain_rows);
        cudaFree(device_descriptor_thresholds);
        cudaFree(device_enemy_rows);
        cudaFree(device_terrains);
        cudaFree(device_contexts);
        cudaFree(device_criterion_keys);
        cudaFree(device_group_offsets);
        cudaFree(device_output);
    };
    if (cudaMalloc(&device_seeds, count * sizeof(std::uint32_t)) != cudaSuccess ||
        cudaMalloc(&device_terrain_rows, count * sizeof(std::uint32_t)) != cudaSuccess ||
        cudaMalloc(&device_descriptor_thresholds, 3u * sizeof(int)) != cudaSuccess ||
        cudaMalloc(
            &device_enemy_rows,
            enemy_row_count * sizeof(EnemyCandidateInput)) != cudaSuccess ||
        cudaMalloc(
            &device_terrains,
            terrain_count * sizeof(EnemyTerrainInput)) != cudaSuccess ||
        cudaMalloc(
            &device_contexts,
            context_count * sizeof(EnemyContextInput)) != cudaSuccess ||
        cudaMalloc(
            &device_criterion_keys,
            criterion_key_count * sizeof(std::uint32_t)) != cudaSuccess ||
        cudaMalloc(
            &device_group_offsets,
            (group_count + 1u) * sizeof(std::uint16_t)) != cudaSuccess ||
        cudaMalloc(&device_output, count * sizeof(std::uint32_t)) != cudaSuccess) {
        cleanup();
        return false;
    }
    if (cudaMemcpy(
            device_seeds,
            seeds,
            count * sizeof(std::uint32_t),
            cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(
            device_terrain_rows,
            terrain_rows,
            count * sizeof(std::uint32_t),
            cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(
            device_descriptor_thresholds,
            descriptor_thresholds,
            3u * sizeof(int),
            cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(
            device_enemy_rows,
            enemy_rows,
            enemy_row_count * sizeof(EnemyCandidateInput),
            cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(
            device_terrains,
            terrains,
            terrain_count * sizeof(EnemyTerrainInput),
            cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(
            device_contexts,
            contexts,
            context_count * sizeof(EnemyContextInput),
            cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(
            device_criterion_keys,
            criterion_keys,
            criterion_key_count * sizeof(std::uint32_t),
            cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(
            device_group_offsets,
            group_offsets,
            (group_count + 1u) * sizeof(std::uint16_t),
            cudaMemcpyHostToDevice) != cudaSuccess) {
        cleanup();
        return false;
    }
    constexpr std::uint32_t threads = 128u;
    const std::uint32_t blocks = static_cast<std::uint32_t>(
        (count + threads - 1u) / threads);
    match_enemy_constraints_kernel<<<blocks, threads>>>(
        device_seeds,
        device_terrain_rows,
        count,
        playthrough,
        mode_threshold,
        device_descriptor_thresholds,
        selector_threshold,
        role_five_threshold,
        selector_value,
        device_enemy_rows,
        enemy_row_count,
        device_terrains,
        terrain_count,
        device_contexts,
        context_count,
        device_criterion_keys,
        device_group_offsets,
        group_count,
        device_output);
    const bool success =
        cudaGetLastError() == cudaSuccess &&
        cudaDeviceSynchronize() == cudaSuccess &&
        cudaMemcpy(
            output_masks,
            device_output,
            count * sizeof(std::uint32_t),
            cudaMemcpyDeviceToHost) == cudaSuccess;
    cleanup();
    return success;
}

bool match_special_rule_constraints_on_cuda(
    const std::uint32_t* seeds,
    const std::uint32_t* scratch_masks,
    std::uint64_t count,
    const SpecialRuleInput* rows,
    std::uint32_t row_count,
    const std::uint16_t* criterion_keys,
    std::uint32_t criterion_key_count,
    const std::uint16_t* group_offsets,
    std::uint32_t group_count,
    std::uint32_t* output_masks) {
    std::uint32_t* device_seeds = nullptr;
    std::uint32_t* device_scratch_masks = nullptr;
    SpecialRuleInput* device_rows = nullptr;
    std::uint16_t* device_criterion_keys = nullptr;
    std::uint16_t* device_group_offsets = nullptr;
    std::uint32_t* device_output = nullptr;
    auto cleanup = [&]() {
        cudaFree(device_seeds);
        cudaFree(device_scratch_masks);
        cudaFree(device_rows);
        cudaFree(device_criterion_keys);
        cudaFree(device_group_offsets);
        cudaFree(device_output);
    };
    if (cudaMalloc(&device_seeds, count * sizeof(std::uint32_t)) != cudaSuccess ||
        cudaMalloc(
            &device_scratch_masks,
            count * sizeof(std::uint32_t)) != cudaSuccess ||
        cudaMalloc(
            &device_rows,
            row_count * sizeof(SpecialRuleInput)) != cudaSuccess ||
        cudaMalloc(
            &device_criterion_keys,
            criterion_key_count * sizeof(std::uint16_t)) != cudaSuccess ||
        cudaMalloc(
            &device_group_offsets,
            (group_count + 1u) * sizeof(std::uint16_t)) != cudaSuccess ||
        cudaMalloc(&device_output, count * sizeof(std::uint32_t)) != cudaSuccess) {
        cleanup();
        return false;
    }
    if (cudaMemcpy(
            device_seeds,
            seeds,
            count * sizeof(std::uint32_t),
            cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(
            device_scratch_masks,
            scratch_masks,
            count * sizeof(std::uint32_t),
            cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(
            device_rows,
            rows,
            row_count * sizeof(SpecialRuleInput),
            cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(
            device_criterion_keys,
            criterion_keys,
            criterion_key_count * sizeof(std::uint16_t),
            cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(
            device_group_offsets,
            group_offsets,
            (group_count + 1u) * sizeof(std::uint16_t),
            cudaMemcpyHostToDevice) != cudaSuccess) {
        cleanup();
        return false;
    }
    constexpr std::uint32_t threads = 128u;
    const std::uint32_t blocks = static_cast<std::uint32_t>(
        (count + threads - 1u) / threads);
    match_special_rule_constraints_kernel<<<blocks, threads>>>(
        device_seeds,
        device_scratch_masks,
        count,
        device_rows,
        row_count,
        device_criterion_keys,
        device_group_offsets,
        group_count,
        device_output);
    const bool success =
        cudaGetLastError() == cudaSuccess &&
        cudaDeviceSynchronize() == cudaSuccess &&
        cudaMemcpy(
            output_masks,
            device_output,
            count * sizeof(std::uint32_t),
            cudaMemcpyDeviceToHost) == cudaSuccess;
    cleanup();
    return success;
}

struct AuxiliaryMatcherView {
    std::uint8_t playthrough;
    int mode_threshold;
    const std::uint32_t* filtered_terrain_rows;
    std::uint32_t filtered_terrain_count;
    std::uint32_t terrain_row_count;
    const std::uint8_t* allowed_terrain_rows;
    const int* descriptor_thresholds;
    int selector_threshold;
    int role_five_threshold;
    std::uint8_t selector_value;
    const EnemyCandidateInput* enemy_rows;
    std::uint32_t enemy_row_count;
    const EnemyTerrainInput* terrains;
    std::uint32_t terrain_count;
    const EnemyContextInput* contexts;
    std::uint32_t context_count;
    const std::uint32_t* enemy_criterion_keys;
    const std::uint16_t* enemy_group_offsets;
    std::uint32_t enemy_group_count;
    std::uint32_t scratch_group_count;
    const SpecialRuleInput* rule_rows;
    std::uint32_t rule_row_count;
    const std::uint16_t* rule_criterion_keys;
    const std::uint16_t* rule_group_offsets;
    std::uint32_t rule_group_count;
};

struct AuxiliaryEvaluation {
    std::uint32_t terrain_row;
    bool terrain_matches;
    std::uint32_t enemy_mask;
    std::uint32_t rule_mask;
};

__host__ __device__ std::uint32_t target_group_mask(std::uint32_t count) {
    return count == 32u ? 0xFFFFFFFFu : (count == 0u ? 0u : ((1u << count) - 1u));
}

__host__ __device__ AuxiliaryEvaluation evaluate_auxiliary_constraints(
    std::uint32_t seed,
    const AuxiliaryMatcherView& view) {
    AuxiliaryEvaluation result{};
    result.terrain_row = generate_terrain_row_index(
        seed,
        view.mode_threshold,
        view.filtered_terrain_rows,
        view.filtered_terrain_count,
        view.terrain_row_count);
    result.terrain_matches =
        result.terrain_row < view.terrain_row_count &&
        view.allowed_terrain_rows[result.terrain_row] != 0u;
    if (!result.terrain_matches) {
        return result;
    }

    const std::uint32_t combined_enemy_group_count =
        view.enemy_group_count + view.scratch_group_count;
    std::uint32_t combined_enemy_mask = 0u;
    if (combined_enemy_group_count != 0u) {
        native_enemy_matcher::match_enemy_constraints_for_seed(
            seed,
            result.terrain_row,
            view.playthrough,
            view.mode_threshold,
            view.descriptor_thresholds,
            view.selector_threshold,
            view.role_five_threshold,
            view.selector_value,
            view.enemy_rows,
            view.enemy_row_count,
            view.terrains,
            view.terrain_count,
            view.contexts,
            view.context_count,
            view.enemy_criterion_keys,
            view.enemy_group_offsets,
            combined_enemy_group_count,
            &combined_enemy_mask);
    }
    result.enemy_mask = combined_enemy_mask & target_group_mask(view.enemy_group_count);
    if (result.enemy_mask != target_group_mask(view.enemy_group_count)) {
        return result;
    }
    if (view.rule_group_count != 0u) {
        const std::uint32_t scratch_mask =
            (combined_enemy_mask >> view.enemy_group_count) &
            target_group_mask(view.scratch_group_count);
        result.rule_mask = match_special_rules_for_seed(
            seed,
            scratch_mask,
            view.rule_rows,
            view.rule_row_count,
            view.rule_criterion_keys,
            view.rule_group_offsets,
            view.rule_group_count);
    }
    return result;
}

__global__ void collect_auxiliary_natural_seeds_kernel(
    const std::uint16_t* values,
    std::uint32_t value_count,
    std::uint64_t start_index,
    std::uint64_t item_count,
    std::uint16_t low16_stride,
    std::uint32_t draw_index,
    std::uint32_t* natural_seeds,
    std::uint64_t* natural_trials,
    unsigned long long* natural_count,
    std::uint64_t natural_capacity) {
    const std::uint64_t item_index =
        static_cast<std::uint64_t>(blockIdx.x) * blockDim.x + threadIdx.x;
    if (item_index >= item_count) {
        return;
    }
    const std::uint64_t flat_index = start_index + item_index;
    const std::uint64_t low_index = flat_index / value_count;
    const std::uint32_t bucket_index =
        static_cast<std::uint32_t>(flat_index % value_count);
    const std::uint16_t low16 = static_cast<std::uint16_t>(
        static_cast<std::uint32_t>(low_index) * low16_stride);
    const std::uint32_t rotation =
        static_cast<std::uint32_t>(low_index % value_count);
    const std::uint16_t high16 = values[(rotation + bucket_index) % value_count];
    std::uint32_t seed = (static_cast<std::uint32_t>(high16) << 16u) | low16;
    for (std::uint32_t draw = 0u; draw < draw_index; ++draw) {
        seed = kLcgInverse * (seed - 1u);
    }
    if (!is_natural_seed(seed)) {
        return;
    }
    const unsigned long long output_index = atomicAdd(natural_count, 1ull);
    if (output_index < natural_capacity) {
        natural_seeds[output_index] = seed;
        natural_trials[output_index] = flat_index + 1u;
    }
}

__global__ void collect_auxiliary_matches_kernel(
    const std::uint32_t* natural_seeds,
    const std::uint64_t* natural_trials,
    std::uint64_t natural_count,
    AuxiliaryMatcherView view,
    bool has_terrain_constraint,
    std::uint32_t* output_seeds,
    std::uint64_t* output_trials,
    unsigned long long* output_count,
    std::uint64_t output_capacity,
    unsigned long long* stage_counts) {
    const std::uint64_t index =
        static_cast<std::uint64_t>(blockIdx.x) * blockDim.x + threadIdx.x;
    if (index >= natural_count) {
        return;
    }
    const AuxiliaryEvaluation result = evaluate_auxiliary_constraints(
        natural_seeds[index], view);
    std::uint32_t stage_index = 1u;
    if (has_terrain_constraint) {
        if (!result.terrain_matches) {
            return;
        }
        atomicAdd(stage_counts + stage_index, 1ull);
        ++stage_index;
    }
    for (std::uint32_t group = 0u; group < view.enemy_group_count; ++group) {
        const std::uint32_t prefix = target_group_mask(group + 1u);
        if ((result.enemy_mask & prefix) != prefix) {
            return;
        }
        atomicAdd(stage_counts + stage_index, 1ull);
        ++stage_index;
    }
    for (std::uint32_t group = 0u; group < view.rule_group_count; ++group) {
        const std::uint32_t prefix = target_group_mask(group + 1u);
        if ((result.rule_mask & prefix) != prefix) {
            return;
        }
        atomicAdd(stage_counts + stage_index, 1ull);
        ++stage_index;
    }
    if (!result.terrain_matches ||
        result.enemy_mask != target_group_mask(view.enemy_group_count) ||
        result.rule_mask != target_group_mask(view.rule_group_count)) {
        return;
    }
    const unsigned long long output_index = atomicAdd(output_count, 1ull);
    if (output_index < output_capacity) {
        output_seeds[output_index] = natural_seeds[index];
        output_trials[output_index] = natural_trials[index];
    }
}

bool collect_auxiliary_pivot_matches_on_cuda(
    const std::uint16_t* values,
    std::uint32_t value_count,
    std::uint64_t start_index,
    std::uint64_t stop_index,
    std::uint16_t low16_stride,
    std::uint32_t draw_index,
    const AuxiliaryMatcherView& host_view,
    bool has_terrain_constraint,
    std::uint32_t* output_seeds,
    std::uint64_t* output_trials,
    std::uint64_t output_capacity,
    std::uint64_t* output_stage_counts,
    std::uint32_t stage_count) {
    const std::uint64_t item_count = stop_index - start_index;
    std::uint16_t* device_values = nullptr;
    std::uint32_t* device_natural_seeds = nullptr;
    std::uint64_t* device_natural_trials = nullptr;
    std::uint32_t* device_output_seeds = nullptr;
    std::uint64_t* device_output_trials = nullptr;
    unsigned long long* device_natural_count = nullptr;
    unsigned long long* device_output_count = nullptr;
    unsigned long long* device_stage_counts = nullptr;
    std::uint32_t* device_filtered_rows = nullptr;
    std::uint8_t* device_allowed_terrain_rows = nullptr;
    int* device_descriptor_thresholds = nullptr;
    EnemyCandidateInput* device_enemy_rows = nullptr;
    EnemyTerrainInput* device_terrains = nullptr;
    EnemyContextInput* device_contexts = nullptr;
    std::uint32_t* device_enemy_keys = nullptr;
    std::uint16_t* device_enemy_offsets = nullptr;
    SpecialRuleInput* device_rule_rows = nullptr;
    std::uint16_t* device_rule_keys = nullptr;
    std::uint16_t* device_rule_offsets = nullptr;
    auto cleanup = [&]() {
        cudaFree(device_values);
        cudaFree(device_natural_seeds);
        cudaFree(device_natural_trials);
        cudaFree(device_output_seeds);
        cudaFree(device_output_trials);
        cudaFree(device_natural_count);
        cudaFree(device_output_count);
        cudaFree(device_stage_counts);
        cudaFree(device_filtered_rows);
        cudaFree(device_allowed_terrain_rows);
        cudaFree(device_descriptor_thresholds);
        cudaFree(device_enemy_rows);
        cudaFree(device_terrains);
        cudaFree(device_contexts);
        cudaFree(device_enemy_keys);
        cudaFree(device_enemy_offsets);
        cudaFree(device_rule_rows);
        cudaFree(device_rule_keys);
        cudaFree(device_rule_offsets);
    };
    const std::uint32_t combined_enemy_groups =
        host_view.enemy_group_count + host_view.scratch_group_count;
    const std::uint32_t enemy_key_count = combined_enemy_groups == 0u
        ? 0u
        : host_view.enemy_group_offsets[combined_enemy_groups];
    const std::uint32_t rule_key_count = host_view.rule_group_count == 0u
        ? 0u
        : host_view.rule_group_offsets[host_view.rule_group_count];
    if (cudaMalloc(&device_values, value_count * sizeof(std::uint16_t)) != cudaSuccess ||
        cudaMalloc(&device_natural_seeds, item_count * sizeof(std::uint32_t)) != cudaSuccess ||
        cudaMalloc(&device_natural_trials, item_count * sizeof(std::uint64_t)) != cudaSuccess ||
        cudaMalloc(&device_output_seeds, output_capacity * sizeof(std::uint32_t)) != cudaSuccess ||
        cudaMalloc(&device_output_trials, output_capacity * sizeof(std::uint64_t)) != cudaSuccess ||
        cudaMalloc(&device_natural_count, sizeof(unsigned long long)) != cudaSuccess ||
        cudaMalloc(&device_output_count, sizeof(unsigned long long)) != cudaSuccess ||
        cudaMalloc(&device_stage_counts, stage_count * sizeof(unsigned long long)) != cudaSuccess ||
        cudaMalloc(&device_filtered_rows, host_view.filtered_terrain_count * sizeof(std::uint32_t)) != cudaSuccess ||
        cudaMalloc(&device_allowed_terrain_rows, host_view.terrain_row_count * sizeof(std::uint8_t)) != cudaSuccess ||
        cudaMalloc(&device_descriptor_thresholds, 3u * sizeof(int)) != cudaSuccess ||
        cudaMalloc(&device_enemy_rows, host_view.enemy_row_count * sizeof(EnemyCandidateInput)) != cudaSuccess ||
        cudaMalloc(&device_terrains, host_view.terrain_count * sizeof(EnemyTerrainInput)) != cudaSuccess ||
        cudaMalloc(&device_contexts, host_view.context_count * sizeof(EnemyContextInput)) != cudaSuccess ||
        (enemy_key_count != 0u && cudaMalloc(&device_enemy_keys, enemy_key_count * sizeof(std::uint32_t)) != cudaSuccess) ||
        (combined_enemy_groups != 0u && cudaMalloc(&device_enemy_offsets, (combined_enemy_groups + 1u) * sizeof(std::uint16_t)) != cudaSuccess) ||
        (host_view.rule_group_count != 0u && cudaMalloc(&device_rule_rows, host_view.rule_row_count * sizeof(SpecialRuleInput)) != cudaSuccess) ||
        (rule_key_count != 0u && cudaMalloc(&device_rule_keys, rule_key_count * sizeof(std::uint16_t)) != cudaSuccess) ||
        (host_view.rule_group_count != 0u && cudaMalloc(&device_rule_offsets, (host_view.rule_group_count + 1u) * sizeof(std::uint16_t)) != cudaSuccess)) {
        cleanup();
        return false;
    }
    unsigned long long zero = 0u;
    if (cudaMemcpy(device_values, values, value_count * sizeof(std::uint16_t), cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(device_filtered_rows, host_view.filtered_terrain_rows, host_view.filtered_terrain_count * sizeof(std::uint32_t), cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(device_allowed_terrain_rows, host_view.allowed_terrain_rows, host_view.terrain_row_count * sizeof(std::uint8_t), cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(device_descriptor_thresholds, host_view.descriptor_thresholds, 3u * sizeof(int), cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(device_enemy_rows, host_view.enemy_rows, host_view.enemy_row_count * sizeof(EnemyCandidateInput), cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(device_terrains, host_view.terrains, host_view.terrain_count * sizeof(EnemyTerrainInput), cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(device_contexts, host_view.contexts, host_view.context_count * sizeof(EnemyContextInput), cudaMemcpyHostToDevice) != cudaSuccess ||
        (enemy_key_count != 0u && cudaMemcpy(device_enemy_keys, host_view.enemy_criterion_keys, enemy_key_count * sizeof(std::uint32_t), cudaMemcpyHostToDevice) != cudaSuccess) ||
        (combined_enemy_groups != 0u && cudaMemcpy(device_enemy_offsets, host_view.enemy_group_offsets, (combined_enemy_groups + 1u) * sizeof(std::uint16_t), cudaMemcpyHostToDevice) != cudaSuccess) ||
        (host_view.rule_group_count != 0u && cudaMemcpy(device_rule_rows, host_view.rule_rows, host_view.rule_row_count * sizeof(SpecialRuleInput), cudaMemcpyHostToDevice) != cudaSuccess) ||
        (rule_key_count != 0u && cudaMemcpy(device_rule_keys, host_view.rule_criterion_keys, rule_key_count * sizeof(std::uint16_t), cudaMemcpyHostToDevice) != cudaSuccess) ||
        (host_view.rule_group_count != 0u && cudaMemcpy(device_rule_offsets, host_view.rule_group_offsets, (host_view.rule_group_count + 1u) * sizeof(std::uint16_t), cudaMemcpyHostToDevice) != cudaSuccess) ||
        cudaMemcpy(device_natural_count, &zero, sizeof(zero), cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemcpy(device_output_count, &zero, sizeof(zero), cudaMemcpyHostToDevice) != cudaSuccess ||
        cudaMemset(device_stage_counts, 0, stage_count * sizeof(unsigned long long)) != cudaSuccess) {
        cleanup();
        return false;
    }
    constexpr std::uint32_t threads = 128u;
    const std::uint32_t raw_blocks = static_cast<std::uint32_t>(
        (item_count + threads - 1u) / threads);
    collect_auxiliary_natural_seeds_kernel<<<raw_blocks, threads>>>(
        device_values,
        value_count,
        start_index,
        item_count,
        low16_stride,
        draw_index,
        device_natural_seeds,
        device_natural_trials,
        device_natural_count,
        item_count);
    unsigned long long natural_count = 0u;
    if (cudaGetLastError() != cudaSuccess ||
        cudaMemcpy(&natural_count, device_natural_count, sizeof(natural_count), cudaMemcpyDeviceToHost) != cudaSuccess ||
        natural_count > item_count) {
        cleanup();
        return false;
    }
    AuxiliaryMatcherView device_view = host_view;
    device_view.filtered_terrain_rows = device_filtered_rows;
    device_view.allowed_terrain_rows = device_allowed_terrain_rows;
    device_view.descriptor_thresholds = device_descriptor_thresholds;
    device_view.enemy_rows = device_enemy_rows;
    device_view.terrains = device_terrains;
    device_view.contexts = device_contexts;
    device_view.enemy_criterion_keys = device_enemy_keys;
    device_view.enemy_group_offsets = device_enemy_offsets;
    device_view.rule_rows = device_rule_rows;
    device_view.rule_criterion_keys = device_rule_keys;
    device_view.rule_group_offsets = device_rule_offsets;
    if (natural_count != 0u) {
        const std::uint32_t match_blocks = static_cast<std::uint32_t>(
            (natural_count + threads - 1u) / threads);
        collect_auxiliary_matches_kernel<<<match_blocks, threads>>>(
            device_natural_seeds,
            device_natural_trials,
            natural_count,
            device_view,
            has_terrain_constraint,
            device_output_seeds,
            device_output_trials,
            device_output_count,
            output_capacity,
            device_stage_counts);
    }
    unsigned long long match_count = 0u;
    if (cudaGetLastError() != cudaSuccess || cudaDeviceSynchronize() != cudaSuccess ||
        cudaMemcpy(&match_count, device_output_count, sizeof(match_count), cudaMemcpyDeviceToHost) != cudaSuccess ||
        match_count > output_capacity ||
        cudaMemcpy(output_stage_counts, device_stage_counts, stage_count * sizeof(unsigned long long), cudaMemcpyDeviceToHost) != cudaSuccess ||
        (match_count != 0u && cudaMemcpy(output_seeds, device_output_seeds, match_count * sizeof(std::uint32_t), cudaMemcpyDeviceToHost) != cudaSuccess) ||
        (match_count != 0u && cudaMemcpy(output_trials, device_output_trials, match_count * sizeof(std::uint64_t), cudaMemcpyDeviceToHost) != cudaSuccess)) {
        cleanup();
        return false;
    }
    output_stage_counts[0] = natural_count;
    cleanup();
    return true;
}

}  // namespace

extern "C" __declspec(dllexport) int cuda_seed_acceleration_available() {
    return cuda_runtime_operational() ? 1 : 0;
}

extern "C" __declspec(dllexport) int seed_accelerator_abi_version() {
    return kSeedAcceleratorAbiVersion;
}

extern "C" __declspec(dllexport) const char* seed_accelerator_build_id() {
#ifdef NIOH3_SEED_ACCELERATOR_BUILD_ID
    return NIOH3_SEED_ACCELERATOR_BUILD_ID;
#else
    return "untracked-source";
#endif
}

extern "C" __declspec(dllexport) int seed_accelerator_set_execution_policy(
    int policy) {
    if (policy != kExecutionPolicyStrictGpu &&
        policy != kExecutionPolicyAllowBulkCpu) {
        return -1;
    }
    g_execution_policy = policy;
    return 0;
}

extern "C" __declspec(dllexport) void seed_accelerator_test_force_cuda_failure(
    int enabled) {
    g_test_force_cuda_failure = enabled != 0 ? 1 : 0;
}

extern "C" __declspec(dllexport) void seed_accelerator_reset_bulk_cpu_call_count() {
    g_bulk_cpu_call_count = 0u;
}

extern "C" __declspec(dllexport) std::uint64_t
seed_accelerator_bulk_cpu_call_count() {
    return g_bulk_cpu_call_count;
}

extern "C" __declspec(dllexport) int seed_accelerator_last_backend() {
    return g_last_backend;
}

extern "C" __declspec(dllexport) int seed_accelerator_last_cuda_error() {
    return g_last_cuda_error;
}

extern "C" __declspec(dllexport) int seed_accelerator_last_cuda_stage() {
    return g_last_cuda_stage;
}

extern "C" __declspec(dllexport) int build_weighted_effect_lookup(
    const std::uint32_t* effect_ids,
    const std::uint32_t* weights,
    std::uint32_t entry_count,
    std::uint32_t* output_effect_ids) {
    if (effect_ids == nullptr || weights == nullptr || entry_count == 0u ||
        entry_count > 4096u || output_effect_ids == nullptr) {
        return -1;
    }
    std::uint32_t total = 0u;
    for (std::uint32_t index = 0u; index < entry_count; ++index) {
        total += weights[index];
    }
    const std::uint32_t upper_count = total + 1u;
    if (upper_count == 0u) {
        return -1;
    }
    for (std::uint32_t value = 0u; value < 65536u; ++value) {
        volatile float random_float =
            static_cast<float>(value) * (1.0f / 65536.0f);
        volatile float count_float = static_cast<float>(upper_count);
        volatile float scaled = random_float * count_float;
        std::uint32_t ticket = static_cast<std::uint32_t>(scaled);
        if (ticket >= upper_count) {
            ticket = upper_count - 1u;
        }
        if (ticket > total) {
            ticket = total;
        }
        bool selected = false;
        for (std::uint32_t index = 0u; index < entry_count; ++index) {
            if (ticket <= weights[index]) {
                output_effect_ids[value] = effect_ids[index];
                selected = true;
                break;
            }
            ticket -= weights[index];
        }
        if (!selected) {
            return -1;
        }
    }
    return 0;
}

extern "C" __declspec(dllexport) int generate_ng3_primary_effect_ids(
    const std::uint32_t* seeds,
    std::uint64_t count,
    const std::uint32_t* normal_lookup,
    const std::uint32_t* promoted_lookup,
    const std::uint8_t* promotion_success_lookup,
    const std::uint8_t* random7_lookup,
    std::uint32_t* output_effect_ids) {
    if (seeds == nullptr || count == 0u || count > 1000000u ||
        normal_lookup == nullptr || promoted_lookup == nullptr ||
        promotion_success_lookup == nullptr || random7_lookup == nullptr ||
        output_effect_ids == nullptr) {
        return -1;
    }
    if (cuda_runtime_operational() &&
        generate_primary_ids_on_cuda(
            seeds,
            count,
            normal_lookup,
            promoted_lookup,
            promotion_success_lookup,
            random7_lookup,
            output_effect_ids)) {
        g_last_backend = 1;
        return 1;
    }
    if (!bulk_cpu_fallback_allowed()) {
        g_last_backend = -2;
        return -2;
    }
    ++g_bulk_cpu_call_count;
    for (std::uint64_t index = 0u; index < count; ++index) {
        std::uint32_t state = lcg_step(seeds[index]);
        state = lcg_step(state);
        const bool promoted = promotion_success_lookup[state >> 16u] != 0u;
        bool primary_promoted = false;
        if (promoted) {
            std::uint8_t order[7] = {0, 1, 2, 3, 4, 5, 6};
            for (std::uint32_t position = 0u; position < 7u; ++position) {
                state = lcg_step(state);
                const std::uint8_t swap_index = random7_lookup[state >> 16u];
                const std::uint8_t temporary = order[position];
                order[position] = order[swap_index];
                order[swap_index] = temporary;
            }
            for (std::uint8_t selected : order) {
                if (selected > 0u && selected < 6u) {
                    primary_promoted = selected == 1u;
                    break;
                }
            }
        }
        state = lcg_step(state);
        const std::uint16_t lottery_u16 = static_cast<std::uint16_t>(state >> 16u);
        output_effect_ids[index] = primary_promoted
            ? promoted_lookup[lottery_u16]
            : normal_lookup[lottery_u16];
    }
    g_last_backend = 0;
    return 0;
}

extern "C" __declspec(dllexport) int generate_ng3_primary_effect_ids_context(
    const std::uint32_t* seeds,
    std::uint64_t count,
    const std::uint32_t* normal_lookup,
    const std::uint32_t* promoted_lookup,
    const std::uint8_t* promotion_success_lookup,
    const std::uint8_t* random7_lookup,
    std::uint32_t pre_promotion_draws,
    std::uint8_t slot_limit,
    std::uint8_t excluded_slot_mask,
    std::uint8_t primary_source_index,
    std::uint32_t* output_effect_ids) {
    if (seeds == nullptr || count == 0u || count > 1000000u ||
        normal_lookup == nullptr || promoted_lookup == nullptr ||
        promotion_success_lookup == nullptr || random7_lookup == nullptr ||
        slot_limit == 0u || slot_limit > 7u || primary_source_index >= slot_limit ||
        (excluded_slot_mask & (1u << primary_source_index)) != 0u ||
        output_effect_ids == nullptr) {
        return -1;
    }
    if (cuda_runtime_operational() &&
        generate_primary_ids_context_on_cuda(
            seeds,
            count,
            normal_lookup,
            promoted_lookup,
            promotion_success_lookup,
            random7_lookup,
            pre_promotion_draws,
            slot_limit,
            excluded_slot_mask,
            primary_source_index,
            output_effect_ids)) {
        g_last_backend = 1;
        return 1;
    }
    if (!bulk_cpu_fallback_allowed()) {
        g_last_backend = -2;
        return -2;
    }
    ++g_bulk_cpu_call_count;
    for (std::uint64_t index = 0u; index < count; ++index) {
        std::uint32_t state = seeds[index];
        for (std::uint32_t draw = 0u; draw < pre_promotion_draws; ++draw) {
            state = lcg_step(state);
        }
        state = lcg_step(state);
        const bool promoted = promotion_success_lookup[state >> 16u] != 0u;
        bool primary_promoted = false;
        if (promoted) {
            std::uint8_t order[7] = {0, 1, 2, 3, 4, 5, 6};
            for (std::uint32_t position = 0u; position < 7u; ++position) {
                state = lcg_step(state);
                const std::uint8_t swap_index = random7_lookup[state >> 16u];
                const std::uint8_t temporary = order[position];
                order[position] = order[swap_index];
                order[swap_index] = temporary;
            }
            for (std::uint8_t selected : order) {
                if (selected >= slot_limit ||
                    (excluded_slot_mask & (1u << selected)) != 0u) {
                    continue;
                }
                primary_promoted = selected == primary_source_index;
                break;
            }
        }
        state = lcg_step(state);
        const std::uint16_t lottery_u16 = static_cast<std::uint16_t>(state >> 16u);
        output_effect_ids[index] = primary_promoted
            ? promoted_lookup[lottery_u16]
            : normal_lookup[lottery_u16];
    }
    g_last_backend = 0;
    return 0;
}

extern "C" __declspec(dllexport) int generate_ng3_r4_primary_effect_ids_multi(
    const std::uint32_t* seeds,
    std::uint64_t count,
    const std::uint8_t* context_by_first_u16,
    std::uint32_t context_count,
    const std::uint32_t* normal_lookups,
    const std::uint32_t* promoted_lookups,
    const std::uint8_t* promotion_success_lookup,
    const std::uint8_t* random7_lookup,
    std::uint32_t* output_effect_ids) {
    if (seeds == nullptr || count == 0u || count > 1000000u ||
        context_by_first_u16 == nullptr || context_count == 0u ||
        context_count > 256u || normal_lookups == nullptr ||
        promoted_lookups == nullptr || promotion_success_lookup == nullptr ||
        random7_lookup == nullptr || output_effect_ids == nullptr) {
        return -1;
    }
    for (std::uint32_t value = 0u; value < 65536u; ++value) {
        if (context_by_first_u16[value] >= context_count) {
            return -1;
        }
    }
    if (cuda_runtime_operational() &&
        generate_r4_primary_ids_multi_on_cuda(
            seeds,
            count,
            context_by_first_u16,
            context_count,
            normal_lookups,
            promoted_lookups,
            promotion_success_lookup,
            random7_lookup,
            output_effect_ids)) {
        g_last_backend = 1;
        return 1;
    }
    if (!bulk_cpu_fallback_allowed()) {
        g_last_backend = -2;
        return -2;
    }
    ++g_bulk_cpu_call_count;
    for (std::uint64_t index = 0u; index < count; ++index) {
        std::uint32_t state = lcg_step(seeds[index]);
        const std::uint32_t context = context_by_first_u16[state >> 16u];
        state = lcg_step(state);
        const bool promoted = promotion_success_lookup[state >> 16u] != 0u;
        bool primary_promoted = false;
        if (promoted) {
            std::uint8_t order[7] = {0, 1, 2, 3, 4, 5, 6};
            for (std::uint32_t position = 0u; position < 7u; ++position) {
                state = lcg_step(state);
                const std::uint8_t swap_index = random7_lookup[state >> 16u];
                const std::uint8_t temporary = order[position];
                order[position] = order[swap_index];
                order[swap_index] = temporary;
            }
            for (std::uint8_t selected : order) {
                if (selected >= 5u || selected == 0u) {
                    continue;
                }
                primary_promoted = selected == 1u;
                break;
            }
        }
        state = lcg_step(state);
        const std::uint32_t lookup_index =
            context * 65536u + (state >> 16u);
        output_effect_ids[index] = primary_promoted
            ? promoted_lookups[lookup_index]
            : normal_lookups[lookup_index];
    }
    g_last_backend = 0;
    return 0;
}

extern "C" __declspec(dllexport) std::uint64_t collect_ng3_r4_primary_pivot_seeds(
    const std::uint16_t* values,
    std::uint32_t value_count,
    std::uint64_t start_index,
    std::uint64_t stop_index,
    std::uint16_t low16_stride,
    const std::uint32_t* allowed_effect_ids,
    std::uint32_t allowed_effect_count,
    const std::uint8_t* context_by_first_u16,
    std::uint32_t context_count,
    const std::uint32_t* normal_lookups,
    const std::uint32_t* promoted_lookups,
    const std::uint8_t* promotion_success_lookup,
    const std::uint8_t* random7_lookup,
    std::uint32_t* output_seeds,
    std::uint64_t* output_trials,
    std::uint64_t output_capacity) {
    if (values == nullptr || value_count == 0u ||
        start_index > stop_index || stop_index - start_index > 50000000u ||
        low16_stride == 0u || (low16_stride & 1u) == 0u ||
        allowed_effect_ids == nullptr || allowed_effect_count == 0u ||
        context_by_first_u16 == nullptr || context_count == 0u ||
        context_count > 256u || normal_lookups == nullptr ||
        promoted_lookups == nullptr || promotion_success_lookup == nullptr ||
        random7_lookup == nullptr || output_seeds == nullptr ||
        output_trials == nullptr || output_capacity == 0u) {
        return UINT64_MAX;
    }
    for (std::uint32_t value = 0u; value < 65536u; ++value) {
        if (context_by_first_u16[value] >= context_count) {
            return UINT64_MAX;
        }
    }
    if (cuda_runtime_operational()) {
        const std::uint64_t count = collect_r4_primary_pivot_seeds_on_cuda(
            values,
            value_count,
            start_index,
            stop_index,
            low16_stride,
            allowed_effect_ids,
            allowed_effect_count,
            context_by_first_u16,
            context_count,
            normal_lookups,
            promoted_lookups,
            promotion_success_lookup,
            random7_lookup,
            output_seeds,
            output_trials,
            output_capacity);
        if (count != UINT64_MAX) {
            g_last_backend = 1;
            return count;
        }
    }
    if (!bulk_cpu_fallback_allowed()) {
        g_last_backend = -2;
        return UINT64_MAX;
    }
    ++g_bulk_cpu_call_count;

    std::uint64_t output_count = 0u;
    for (std::uint64_t flat_index = start_index; flat_index < stop_index; ++flat_index) {
        const std::uint64_t low_index = flat_index / value_count;
        const std::uint32_t bucket_index =
            static_cast<std::uint32_t>(flat_index % value_count);
        const std::uint16_t low16 = static_cast<std::uint16_t>(
            static_cast<std::uint32_t>(low_index) * low16_stride);
        const std::uint32_t rotation =
            static_cast<std::uint32_t>(low_index % value_count);
        const std::uint16_t high16 = values[(rotation + bucket_index) % value_count];
        const std::uint32_t pivot_state =
            (static_cast<std::uint32_t>(high16) << 16u) | low16;
        const std::uint32_t seed = kLcgInverse * (pivot_state - 1u);
        if (!is_natural_seed(seed)) {
            continue;
        }
        std::uint32_t state = lcg_step(seed);
        const std::uint32_t context = context_by_first_u16[state >> 16u];
        state = lcg_step(state);
        const bool promoted = promotion_success_lookup[state >> 16u] != 0u;
        bool primary_promoted = false;
        if (promoted) {
            std::uint8_t order[7] = {0, 1, 2, 3, 4, 5, 6};
            for (std::uint32_t position = 0u; position < 7u; ++position) {
                state = lcg_step(state);
                const std::uint8_t swap_index = random7_lookup[state >> 16u];
                const std::uint8_t temporary = order[position];
                order[position] = order[swap_index];
                order[swap_index] = temporary;
            }
            for (std::uint8_t selected : order) {
                if (selected >= 5u || selected == 0u) {
                    continue;
                }
                primary_promoted = selected == 1u;
                break;
            }
        }
        state = lcg_step(state);
        const std::uint32_t lookup_index = context * 65536u + (state >> 16u);
        const std::uint32_t effect_id = primary_promoted
            ? promoted_lookups[lookup_index]
            : normal_lookups[lookup_index];
        bool matches = false;
        for (std::uint32_t index = 0u; index < allowed_effect_count; ++index) {
            if (effect_id == allowed_effect_ids[index]) {
                matches = true;
                break;
            }
        }
        if (!matches) {
            continue;
        }
        if (output_count >= output_capacity) {
            return UINT64_MAX;
        }
        output_seeds[output_count] = seed;
        output_trials[output_count] = flat_index + 1u;
        ++output_count;
    }
    g_last_backend = 0;
    return output_count;
}

extern "C" __declspec(dllexport) int generate_terrain_row_indices(
    const std::uint32_t* seeds,
    std::uint64_t count,
    int mode_threshold,
    const std::uint32_t* filtered_rows,
    std::uint32_t filtered_count,
    std::uint32_t terrain_row_count,
    std::uint32_t* output_rows) {
    if (seeds == nullptr || count == 0u || count > 1000000u ||
        filtered_rows == nullptr || filtered_count == 0u ||
        terrain_row_count == 0u || output_rows == nullptr) {
        return -1;
    }
    for (std::uint32_t index = 0u; index < filtered_count; ++index) {
        if (filtered_rows[index] >= terrain_row_count) {
            return -1;
        }
    }
    if (cuda_runtime_operational() &&
        generate_terrain_rows_on_cuda(
            seeds,
            count,
            mode_threshold,
            filtered_rows,
            filtered_count,
            terrain_row_count,
            output_rows)) {
        g_last_backend = 1;
        return 1;
    }
    if (!bulk_cpu_fallback_allowed()) {
        g_last_backend = -2;
        return -2;
    }
    ++g_bulk_cpu_call_count;
    for (std::uint64_t index = 0u; index < count; ++index) {
        output_rows[index] = generate_terrain_row_index(
            seeds[index],
            mode_threshold,
            filtered_rows,
            filtered_count,
            terrain_row_count);
    }
    g_last_backend = 0;
    return 0;
}

extern "C" __declspec(dllexport) int match_enemy_constraints(
    const std::uint32_t* seeds,
    const std::uint32_t* terrain_rows,
    std::uint64_t count,
    std::uint8_t playthrough,
    int mode_threshold,
    const int* descriptor_thresholds,
    int selector_threshold,
    int role_five_threshold,
    std::uint8_t selector_value,
    const EnemyCandidateInput* enemy_rows,
    std::uint32_t enemy_row_count,
    const EnemyTerrainInput* terrains,
    std::uint32_t terrain_count,
    const EnemyContextInput* contexts,
    std::uint32_t context_count,
    const std::uint32_t* criterion_keys,
    std::uint32_t criterion_key_count,
    const std::uint16_t* group_offsets,
    std::uint32_t group_count,
    std::uint32_t* output_masks) {
    if (seeds == nullptr || terrain_rows == nullptr || count == 0u ||
        count > 1000000u || playthrough == 0u || playthrough > 5u ||
        descriptor_thresholds == nullptr || enemy_rows == nullptr ||
        enemy_row_count == 0u ||
        enemy_row_count > native_enemy_matcher::kMaximumEnemyRows ||
        terrains == nullptr || terrain_count == 0u || contexts == nullptr ||
        context_count == 0u || criterion_keys == nullptr ||
        criterion_key_count == 0u || group_offsets == nullptr ||
        group_count == 0u ||
        group_count > native_enemy_matcher::kMaximumCriteriaGroups ||
        group_offsets[0] != 0u ||
        group_offsets[group_count] != criterion_key_count ||
        output_masks == nullptr) {
        return -1;
    }
    for (std::uint32_t index = 0u; index < count; ++index) {
        if (terrain_rows[index] >= terrain_count) {
            return -1;
        }
    }
    for (std::uint32_t group = 0u; group < group_count; ++group) {
        if (group_offsets[group] >= group_offsets[group + 1u]) {
            return -1;
        }
    }
    if (cuda_runtime_operational() &&
        match_enemy_constraints_on_cuda(
            seeds,
            terrain_rows,
            count,
            playthrough,
            mode_threshold,
            descriptor_thresholds,
            selector_threshold,
            role_five_threshold,
            selector_value,
            enemy_rows,
            enemy_row_count,
            terrains,
            terrain_count,
            contexts,
            context_count,
            criterion_keys,
            criterion_key_count,
            group_offsets,
            group_count,
            output_masks)) {
        g_last_backend = 1;
        return 1;
    }
    if (!bulk_cpu_fallback_allowed()) {
        g_last_backend = -2;
        return -2;
    }
    ++g_bulk_cpu_call_count;
    for (std::uint64_t index = 0u; index < count; ++index) {
        std::uint32_t observed_mask = 0u;
        native_enemy_matcher::match_enemy_constraints_for_seed(
                seeds[index],
                terrain_rows[index],
                playthrough,
                mode_threshold,
                descriptor_thresholds,
                selector_threshold,
                role_five_threshold,
                selector_value,
                enemy_rows,
                enemy_row_count,
                terrains,
                terrain_count,
                contexts,
                context_count,
                criterion_keys,
                group_offsets,
                group_count,
                &observed_mask);
        output_masks[index] = observed_mask;
    }
    g_last_backend = 0;
    return 0;
}

extern "C" __declspec(dllexport) int match_special_rule_constraints(
    const std::uint32_t* seeds,
    const std::uint32_t* scratch_masks,
    std::uint64_t count,
    const SpecialRuleInput* rows,
    std::uint32_t row_count,
    const std::uint16_t* criterion_keys,
    std::uint32_t criterion_key_count,
    const std::uint16_t* group_offsets,
    std::uint32_t group_count,
    std::uint32_t* output_masks) {
    if (seeds == nullptr || scratch_masks == nullptr || count == 0u ||
        count > 1000000u || rows == nullptr || row_count == 0u ||
        row_count > 1024u || criterion_keys == nullptr ||
        criterion_key_count == 0u || group_offsets == nullptr ||
        group_count == 0u ||
        group_count > native_enemy_matcher::kMaximumCriteriaGroups ||
        group_offsets[0] != 0u ||
        group_offsets[group_count] != criterion_key_count ||
        output_masks == nullptr) {
        return -1;
    }
    for (std::uint32_t group = 0u; group < group_count; ++group) {
        if (group_offsets[group] >= group_offsets[group + 1u]) {
            return -1;
        }
    }
    if (cuda_runtime_operational() &&
        match_special_rule_constraints_on_cuda(
            seeds,
            scratch_masks,
            count,
            rows,
            row_count,
            criterion_keys,
            criterion_key_count,
            group_offsets,
            group_count,
            output_masks)) {
        g_last_backend = 1;
        return 1;
    }
    if (!bulk_cpu_fallback_allowed()) {
        g_last_backend = -2;
        return -2;
    }
    ++g_bulk_cpu_call_count;
    for (std::uint64_t index = 0u; index < count; ++index) {
        output_masks[index] = match_special_rules_for_seed(
            seeds[index],
            scratch_masks[index],
            rows,
            row_count,
            criterion_keys,
            group_offsets,
            group_count);
    }
    g_last_backend = 0;
    return 0;
}

extern "C" __declspec(dllexport) std::uint64_t collect_auxiliary_pivot_matches(
    const std::uint16_t* values,
    std::uint32_t value_count,
    std::uint64_t start_index,
    std::uint64_t stop_index,
    std::uint16_t low16_stride,
    std::uint32_t draw_index,
    std::uint8_t playthrough,
    int mode_threshold,
    const std::uint32_t* filtered_terrain_rows,
    std::uint32_t filtered_terrain_count,
    std::uint32_t terrain_row_count,
    const std::uint8_t* allowed_terrain_rows,
    std::uint32_t has_terrain_constraint,
    const int* descriptor_thresholds,
    int selector_threshold,
    int role_five_threshold,
    std::uint8_t selector_value,
    const EnemyCandidateInput* enemy_rows,
    std::uint32_t enemy_row_count,
    const EnemyTerrainInput* terrains,
    std::uint32_t terrain_count,
    const EnemyContextInput* contexts,
    std::uint32_t context_count,
    const std::uint32_t* enemy_criterion_keys,
    std::uint32_t enemy_criterion_key_count,
    const std::uint16_t* enemy_group_offsets,
    std::uint32_t enemy_group_count,
    std::uint32_t scratch_group_count,
    const SpecialRuleInput* rule_rows,
    std::uint32_t rule_row_count,
    const std::uint16_t* rule_criterion_keys,
    std::uint32_t rule_criterion_key_count,
    const std::uint16_t* rule_group_offsets,
    std::uint32_t rule_group_count,
    std::uint32_t* output_seeds,
    std::uint64_t* output_trials,
    std::uint64_t output_capacity,
    std::uint64_t* output_stage_counts,
    std::uint32_t stage_count) {
    const std::uint32_t combined_enemy_group_count =
        enemy_group_count + scratch_group_count;
    const std::uint32_t expected_stage_count = 1u +
        (has_terrain_constraint != 0u ? 1u : 0u) +
        enemy_group_count + rule_group_count;
    if (values == nullptr || value_count == 0u || start_index > stop_index ||
        stop_index - start_index > 8000000u || low16_stride == 0u ||
        (low16_stride & 1u) == 0u || draw_index == 0u || draw_index > 64u ||
        playthrough == 0u || playthrough > 5u || filtered_terrain_rows == nullptr ||
        filtered_terrain_count == 0u || terrain_row_count == 0u ||
        allowed_terrain_rows == nullptr || has_terrain_constraint > 1u ||
        descriptor_thresholds == nullptr || enemy_rows == nullptr ||
        enemy_row_count == 0u ||
        enemy_row_count > native_enemy_matcher::kMaximumEnemyRows ||
        terrains == nullptr || terrain_count != terrain_row_count ||
        contexts == nullptr || context_count == 0u ||
        combined_enemy_group_count > native_enemy_matcher::kMaximumCriteriaGroups ||
        (combined_enemy_group_count != 0u &&
            (enemy_criterion_keys == nullptr || enemy_criterion_key_count == 0u ||
             enemy_group_offsets == nullptr || enemy_group_offsets[0] != 0u ||
             enemy_group_offsets[combined_enemy_group_count] != enemy_criterion_key_count)) ||
        rule_group_count > native_enemy_matcher::kMaximumCriteriaGroups ||
        (rule_group_count != 0u &&
            (scratch_group_count == 0u || rule_rows == nullptr || rule_row_count == 0u ||
             rule_criterion_keys == nullptr || rule_criterion_key_count == 0u ||
             rule_group_offsets == nullptr || rule_group_offsets[0] != 0u ||
             rule_group_offsets[rule_group_count] != rule_criterion_key_count)) ||
        output_seeds == nullptr || output_trials == nullptr || output_capacity == 0u ||
        output_stage_counts == nullptr || stage_count != expected_stage_count) {
        return UINT64_MAX;
    }
    if (start_index == stop_index) {
        for (std::uint32_t index = 0u; index < stage_count; ++index) {
            output_stage_counts[index] = 0u;
        }
        return 0u;
    }
    for (std::uint32_t index = 0u; index < filtered_terrain_count; ++index) {
        if (filtered_terrain_rows[index] >= terrain_row_count) {
            return UINT64_MAX;
        }
    }
    for (std::uint32_t group = 0u; group < combined_enemy_group_count; ++group) {
        if (enemy_group_offsets[group] >= enemy_group_offsets[group + 1u]) {
            return UINT64_MAX;
        }
    }
    for (std::uint32_t group = 0u; group < rule_group_count; ++group) {
        if (rule_group_offsets[group] >= rule_group_offsets[group + 1u]) {
            return UINT64_MAX;
        }
    }

    const AuxiliaryMatcherView view{
        playthrough,
        mode_threshold,
        filtered_terrain_rows,
        filtered_terrain_count,
        terrain_row_count,
        allowed_terrain_rows,
        descriptor_thresholds,
        selector_threshold,
        role_five_threshold,
        selector_value,
        enemy_rows,
        enemy_row_count,
        terrains,
        terrain_count,
        contexts,
        context_count,
        enemy_criterion_keys,
        enemy_group_offsets,
        enemy_group_count,
        scratch_group_count,
        rule_rows,
        rule_row_count,
        rule_criterion_keys,
        rule_group_offsets,
        rule_group_count,
    };
    if (cuda_runtime_operational() &&
        collect_auxiliary_pivot_matches_on_cuda(
            values,
            value_count,
            start_index,
            stop_index,
            low16_stride,
            draw_index,
            view,
            has_terrain_constraint != 0u,
            output_seeds,
            output_trials,
            output_capacity,
            output_stage_counts,
            stage_count)) {
        g_last_backend = 1;
        std::uint64_t match_count = output_stage_counts[stage_count - 1u];
        if (enemy_group_count == 0u && rule_group_count == 0u &&
            has_terrain_constraint == 0u) {
            match_count = output_stage_counts[0];
        }
        return match_count;
    }
    if (!bulk_cpu_fallback_allowed()) {
        g_last_backend = -2;
        return UINT64_MAX;
    }

    ++g_bulk_cpu_call_count;
    for (std::uint32_t index = 0u; index < stage_count; ++index) {
        output_stage_counts[index] = 0u;
    }
    std::uint64_t output_count = 0u;
    for (std::uint64_t flat_index = start_index; flat_index < stop_index; ++flat_index) {
        const std::uint64_t low_index = flat_index / value_count;
        const std::uint32_t bucket_index =
            static_cast<std::uint32_t>(flat_index % value_count);
        const std::uint16_t low16 = static_cast<std::uint16_t>(
            static_cast<std::uint32_t>(low_index) * low16_stride);
        const std::uint32_t rotation =
            static_cast<std::uint32_t>(low_index % value_count);
        const std::uint16_t high16 = values[(rotation + bucket_index) % value_count];
        std::uint32_t seed = (static_cast<std::uint32_t>(high16) << 16u) | low16;
        for (std::uint32_t draw = 0u; draw < draw_index; ++draw) {
            seed = kLcgInverse * (seed - 1u);
        }
        if (!is_natural_seed(seed)) {
            continue;
        }
        ++output_stage_counts[0];
        const AuxiliaryEvaluation result = evaluate_auxiliary_constraints(seed, view);
        std::uint32_t stage_index = 1u;
        if (has_terrain_constraint != 0u) {
            if (!result.terrain_matches) {
                continue;
            }
            ++output_stage_counts[stage_index++];
        }
        bool accepted = result.terrain_matches;
        for (std::uint32_t group = 0u; accepted && group < enemy_group_count; ++group) {
            const std::uint32_t prefix = target_group_mask(group + 1u);
            accepted = (result.enemy_mask & prefix) == prefix;
            if (accepted) {
                ++output_stage_counts[stage_index];
            }
            ++stage_index;
        }
        for (std::uint32_t group = 0u; accepted && group < rule_group_count; ++group) {
            const std::uint32_t prefix = target_group_mask(group + 1u);
            accepted = (result.rule_mask & prefix) == prefix;
            if (accepted) {
                ++output_stage_counts[stage_index];
            }
            ++stage_index;
        }
        if (!accepted) {
            continue;
        }
        if (output_count >= output_capacity) {
            return UINT64_MAX;
        }
        output_seeds[output_count] = seed;
        output_trials[output_count] = flat_index + 1u;
        ++output_count;
    }
    g_last_backend = 0;
    return output_count;
}

extern "C" __declspec(dllexport) std::uint64_t collect_natural_pivot_seeds(
    const std::uint16_t* values,
    std::uint32_t value_count,
    std::uint64_t start_index,
    std::uint64_t stop_index,
    std::uint16_t low16_stride,
    std::uint32_t draw_index,
    std::uint32_t* output_seeds,
    std::uint64_t* output_trials,
    std::uint64_t output_capacity) {
    if (values == nullptr || value_count == 0u || start_index > stop_index ||
        low16_stride == 0u || (low16_stride & 1u) == 0u || draw_index == 0u ||
        draw_index > 64u) {
        return UINT64_MAX;
    }
    if (cuda_runtime_operational()) {
        const std::uint64_t cuda_result = collect_on_cuda(
            values,
            value_count,
            start_index,
            stop_index,
            low16_stride,
            draw_index,
            output_seeds,
            output_trials,
            output_capacity);
        if (cuda_result != UINT64_MAX) {
            g_last_backend = 1;
            return cuda_result;
        }
    }
    if (!bulk_cpu_fallback_allowed()) {
        g_last_backend = -2;
        return UINT64_MAX;
    }
    ++g_bulk_cpu_call_count;
    g_last_backend = 0;
    return collect_on_cpu(
        values,
        value_count,
        start_index,
        stop_index,
        low16_stride,
        draw_index,
        output_seeds,
        output_trials,
        output_capacity);
}


#include "native_pc3_search_host.inl"
#include "native_pc3_search_device.inl"
#include <cstring>
#include <map>
#include <memory>
#include <mutex>
#include <new>
#include <vector>

namespace {
namespace pc3 = pc3_host;

// Bit-exact CUDA-specialized PC3 ABI v3 evaluator:
// - Precompiles read-only per-plan acceleration tables once on upload:
//   O(1) effect_id->row LUT, bucketed compact effect pools, O(1) branch mode/terrain tables,
//   O(1) terrain/attempts/grace/R4-primary bitsets, enemy/rule group masks, and Barrett div.
// - Supports full PC 3.x projections directly on GPU: FirstClear reveal (R3/R4/R5),
//   R5 Revision painting, R3/R4 rev-2 Unfinished Masterpiece + TemporaryFill prior + Upgrade.
// - Runs cheap criteria (terrain/attempts/grace) BEFORE stage_slots on total-auxiliary plans.
// - Evaluates enemy criteria in a single wave pass when no EnemyOccurrence is requested.
// - Skips auxiliary kernel completely when no enemy/rule/occurrence criteria exist.
// - Caches validated plans (skipping per-window CPU validate) and uses a single sync on 0-hit windows.
namespace pc3_fast {

struct FastEffect {
    uint32_t weight;
    uint32_t m3;
    uint32_t m4;
    uint16_t row;
    uint16_t group;
    uint16_t id;
    uint8_t cat;
    uint8_t pad;
};
static_assert(sizeof(FastEffect) == 20u, "FastEffect layout");

struct FastDiv {
    uint32_t d;
    uint32_t magic;
    uint32_t shift;
    uint32_t is_pow2;
};

struct AccelHeader {
    const uint16_t* __restrict__ id_to_row;
    const FastEffect* __restrict__ buckets;
    const uint32_t* __restrict__ r4_primary_ok;   // 2 * 2048 words when R4_PRIMARY_PIVOT
    const uint32_t* __restrict__ cur_grace_ok;    // 2048 words when has_cur_grace
    const uint32_t* __restrict__ mp_grace_ok;     // 2048 words when has_mp_grace
    const uint32_t* __restrict__ enemy_grp_mask;  // enemy_count words when fast_enemy_groups
    uint32_t bucket_off[12];
    uint32_t bucket_len[12];
    uint32_t mode_count[3];
    uint8_t modes[3][32];
    uint32_t terrain_count[3];
    uint8_t terrains[3][256];
    uint32_t terrain_ok[8];
    uint32_t attempts_ok[8];
    FastDiv pivot_div;
    uint32_t flags;             // bit0: has_non_grace_cheap, bit1: has_cur_grace, bit2: has_mp_grace, bit3: has_aux_criteria, bit4: fast_enemy_groups
    uint32_t enemy_target_mask; // target mask for fast kind==7 single-pass matching
};

struct Plan {
    const uint* __restrict__ data;
    const AccelHeader* __restrict__ accel;
};

__device__ __forceinline__ uint word(Plan p, uint i) {
    return __ldg(p.data + i);
}
__device__ __forceinline__ float fbits(uint bits) { return __uint_as_float(bits); }
__device__ __forceinline__ float fsub(float a, float b) { return __fsub_rn(a, b); }
__device__ __forceinline__ float fabs32(float v) { return fabsf(v); }
__device__ __forceinline__ uint index_u16(uint w, uint n) {
    const float scale = __fmul_rn(__uint2float_rn(w), 0.0000152587890625f);
    return min(n - 1u, __float2uint_rz(__fmul_rn(scale, __uint2float_rn(n))));
}
__device__ __forceinline__ uint sec_count(Plan p, uint s) { return word(p, 17u + 2u * s); }
__device__ __forceinline__ uint sec_off(Plan p, uint s) { return word(p, 16u + 2u * s); }
__device__ __forceinline__ uint sec_row(Plan p, uint s, uint i) {
    return sec_off(p, s) + P3_STRIDE[s] * i;
}
__device__ __forceinline__ uint sec_at(Plan p, uint s, uint i, uint field) {
    return word(p, sec_row(p, s, i) + field);
}
__device__ __forceinline__ uint cfg(Plan p, uint field) {
    return word(p, sec_off(p, 0u) + field);
}
__device__ __forceinline__ uint next_u16(uint& rng) {
    rng = rng * 69069u + 1u;
    return rng >> 16;
}
__device__ __forceinline__ uint rule_ticket(uint& rng, uint rev, uint total) {
    const uint first = next_u16(rng);
    if (rev == 1u) return index_u16(first, total);
    const uint second = next_u16(rng);
    return ((first << 16) | second) % total;
}

__device__ __forceinline__ void fast_divmod(uint x, const FastDiv& fd, uint& q, uint& r) {
    if (fd.d == 1u) {
        q = x;
        r = 0u;
    } else if (fd.is_pow2 != 0u) {
        q = x >> fd.shift;
        r = x & (fd.d - 1u);
    } else {
        const uint t = __umulhi(x, fd.magic);
        q = (t + ((x - t) >> 1)) >> (fd.shift - 1u);
        r = x - q * fd.d;
    }
}

__device__ __forceinline__ uint enumerate(Plan p, uint family, uint flat) {
    if (word(p, 10u) == 1u) {
        const FastDiv fd = p.accel->pivot_div;
        const uint base = sec_off(p, 1u);
        uint low = 0u, bucket = 0u;
        fast_divmod(flat, fd, low, bucket);
        uint low_q = 0u, low_mod = 0u;
        fast_divmod(low, fd, low_q, low_mod);
        uint idx = low_mod + bucket;
        if (idx >= fd.d) idx -= fd.d;
        const uint high = word(p, base + idx);
        const uint seed = (high << 16) | ((low * word(p, 11u)) & 65535u);
        return (seed - 1u) * 0xa5e2a705u;
    }
    const uint f = sec_row(p, 2u, family);
    uint seed = (word(p, sec_off(p, 1u) + word(p, f) + (flat >> 16)) << 16) | (flat & 65535u);
    const uint pivot = word(p, f + 2u);
    const uint promotion = word(p, f + 3u);
    uint promoted = 0u;
    for (uint draw = pivot; draw > 0u; --draw) {
        if (draw == promotion) promoted = seed >> 16;
        seed = (seed - 1u) * 0xa5e2a705u;
    }
    const uint r_start = sec_off(p, 3u) + word(p, f + 4u);
    const uint r_count = word(p, f + 5u);
    for (uint i = 0u; i < r_count; ++i) {
        const uint range = word(p, r_start + i);
        if (promoted >= (range & 65535u) && promoted <= (range >> 16)) return seed;
    }
    return P3_NONE;
}

__device__ __forceinline__ bool group_contains(Plan p, uint group, uint key) {
    const uint g = sec_row(p, 16u, group);
    const uint alt_base = sec_off(p, 17u) + 3u * word(p, g + 2u);
    const uint alt_n = word(p, g + 3u);
    for (uint i = 0u; i < alt_n; ++i) {
        if (word(p, alt_base + 3u * i) == key) return true;
    }
    return false;
}

__device__ __forceinline__ bool resolve_context(Plan p, uint seed, P3Record& r) {
    uint rng = ((seed & 0x01e3c78fu) << 3) | ((seed >> 4) & 0xe1c387u);
    uint branch = 2u;
    if (index_u16(next_u16(rng), 10000u) >= cfg(p, 3u)) {
        branch = index_u16(next_u16(rng), 2u) == 0u ? 1u : 0u;
    }
    const uint mn = p.accel->mode_count[branch];
    if (mn == 0u) return false;
    r.mode = p.accel->modes[branch][index_u16(next_u16(rng), mn)];

    rng = ((seed >> 14) & 0x3fffu) | ((seed & 0x3fffu) << 14);
    const uint tn = p.accel->terrain_count[branch];
    if (tn == 0u) return false;
    r.terrain = p.accel->terrains[branch][index_u16(next_u16(rng), tn)];
    return true;
}

__device__ __forceinline__ bool cheap_non_grace_fast(Plan p, const P3Record& r) {
    if ((p.accel->flags & 1u) == 0u) return true;
    if (((p.accel->terrain_ok[r.terrain >> 5] >> (r.terrain & 31u)) & 1u) == 0u) return false;
    const uint mask = 0x001fc07fu;
    const uint seed = r.seed | word(p, 9u);
    uint rng = ((seed & mask) << 7) | ((seed >> 7) & mask);
    const uint low = cfg(p, 10u);
    const uint attempts = low + index_u16(next_u16(rng), cfg(p, 11u) - low + 1u);
    return ((p.accel->attempts_ok[attempts >> 5] >> (attempts & 31u)) & 1u) != 0u;
}

__device__ __forceinline__ uint ticket_threshold(uint base_bits, uint step_bits, uint cap_cut, uint pity) {
    const float base = __uint_as_float(base_bits);
    const float step = __uint_as_float(step_bits);
    const float prob = __fadd_rn(base, __fmul_rn(__uint2float_rn(pity), step));
    const uint cut = __float2uint_rz(__fmul_rn(prob, 10000.0f));
    return min(cap_cut, cut);
}

__device__ __forceinline__ bool finishing_accepted(Plan p, uint seed) {
    const uint base_bits = word(p, 14u);
    const uint step_bits = word(p, 15u);
    const uint cap_cut = cfg(p, 15u) >> 16;
    uint rng = seed & 0x0fffffffu;
    for (uint pity = 0u; pity <= 100u; ++pity) {
        const uint cut = ticket_threshold(base_bits, step_bits, cap_cut, pity);
        if (index_u16(next_u16(rng), 10000u) < cut) return true;
    }
    return false;
}

__device__ __forceinline__ uint painting_attempts(Plan p, uint seed) {
    const uint base_bits = word(p, 14u);
    const uint step_bits = word(p, 15u);
    const uint cap_cut = cfg(p, 15u) >> 16;
    uint rng = ~(seed & 0x0fffffffu);
    for (uint step = 0u; step <= 255u; ++step) {
        const uint cut = ticket_threshold(base_bits, step_bits, cap_cut, step);
        if (index_u16(next_u16(rng), 10000u) < cut) return step + 1u;
    }
    return 0u;
}

struct Slots {
    uint rows[7];
    uint meta[7];
    uint count;
};

__device__ __forceinline__ P3Slot read_slot(const Slots& s, uint idx) {
    uint row = 0u, meta = 0u;
    #pragma unroll
    for (uint i = 0u; i < 7u; ++i) {
        if (i == idx) { row = s.rows[i]; meta = s.meta[i]; }
    }
    return {row, meta};
}

__device__ __forceinline__ void set_slot(Slots& s, uint idx, P3Slot slot) {
    #pragma unroll
    for (uint i = 0u; i < 7u; ++i) {
        if (i == idx) { s.rows[i] = slot.row; s.meta[i] = slot.metadata; }
    }
}

__device__ __forceinline__ uint find_effect(Plan p, uint id) {
    const uint16_t row = __ldg(p.accel->id_to_row + id);
    return row == 0xFFFFu ? P3_NONE : static_cast<uint>(row);
}

__device__ __forceinline__ uint effect_id_of(Plan p, uint row) {
    return word(p, sec_off(p, 6u) + 12u * row);
}

__device__ __forceinline__ uint promotion_mask(Plan p, uint reserved, uint& rng) {
    const uint n = cfg(p, 0u);
    const uint trials = cfg(p, 1u);
    const uint cut = cfg(p, 2u);
    uint promotion = 0u;
    for (uint i = 0u; i < trials; ++i) {
        if (index_u16(next_u16(rng), 10000u) < cut) ++promotion;
    }
    uint marked = 0u;
    if (promotion != 0u && word(p, 5u) >= 3u) {
        uint ord = 0x06543210u;
        #pragma unroll
        for (uint i = 0u; i < 7u; ++i) {
            const uint j = index_u16(next_u16(rng), 7u);
            const uint si = 4u * i;
            const uint sj = 4u * j;
            const uint vi = (ord >> si) & 0xfu;
            const uint vj = (ord >> sj) & 0xfu;
            ord = (ord & ~((0xfu << si) | (0xfu << sj))) | (vj << si) | (vi << sj);
        }
        #pragma unroll
        for (uint i = 0u; i < 7u; ++i) {
            if (promotion != 0u) {
                const uint j = (ord >> (4u * i)) & 0xfu;
                if (j >= reserved && j < n) {
                    marked |= 1u << (j - reserved);
                    --promotion;
                }
            }
        }
    }
    return marked;
}

__device__ __forceinline__ bool r4_pivot_accepts_fast(Plan p, uint seed) {
    uint rng = seed;
    next_u16(rng); // Grace draw
    const uint bonus = promotion_mask(p, 1u, rng) & 1u;
    const uint draw = next_u16(rng);
    const uint w = __ldg(p.accel->r4_primary_ok + bonus * 2048u + (draw >> 5));
    return ((w >> (draw & 31u)) & 1u) != 0u;
}

__device__ __forceinline__ uint roll_percent(Plan p, uint table, uint& rng) {
    const uint base = sec_off(p, 8u);
    const uint a = word(p, base + next_u16(rng));
    const uint b = word(p, base + next_u16(rng));
    return min(100u, word(p, base + 65536u + 2116u * table + 46u * a + b));
}

__device__ __forceinline__ P3Slot make_slot(Plan p, uint effect, uint roll, uint slot, uint flags, bool fill) {
    const uint erow = sec_off(p, 6u) + 12u * effect;
    uint category = word(p, erow + 5u);
    if (fill && sec_count(p, 20u) != 0u) {
        category = word(p, sec_off(p, 20u) + effect);
    }
    const uint effect_flags = word(p, erow + 6u) | ((word(p, erow + 7u) & 1u) << 2) | flags;
    return {effect, roll | ((category | (slot == 0u ? 64u : 0u)) << 8) | (effect_flags << 16)};
}

__device__ __forceinline__ uint draw_effect(
    Plan p,
    const Slots& source,
    const Slots& prior,
    uint target,
    uint special,
    uint bonus,
    uint column,
    uint alternate,
    uint old_id,
    uint& rng) {
    const bool is_stage = (column == 0u);
    const uint eff_base = sec_off(p, 6u);
    const uint cat_base = sec_off(p, 7u);
    const uint cat_count = sec_count(p, 7u);
    const uint cap_field = (column == 2u) ? 10u : 1u;

    uint cat_avail_mask = 0u;
    for (uint k = 0u; k < cat_count; ++k) {
        const uint crow = cat_base + 11u * k;
        const uint cat = word(p, crow);
        const uint cap = word(p, crow + cap_field);
        if (cap == 0u) continue;
        uint used = 0u;
        #pragma unroll
        for (uint j = 0u; j < 7u; ++j) {
            if (j >= source.count || j == target) continue;
            if (!is_stage && (source.meta[j] & 0x30000u) != 0u) continue;
            const uint cur = is_stage ? word(p, eff_base + 12u * source.rows[j] + 2u)
                                      : ((source.meta[j] >> 8) & 63u);
            if (cur == cat) ++used;
        }
        if (used < cap) cat_avail_mask |= (1u << cat);
    }
    if (cat_avail_mask == 0u) return P3_NONE;

    uint src_grp[7], src_m3[7], src_m4[7];
    uint pri_grp[7], pri_m3[7], pri_m4[7];
    #pragma unroll
    for (uint j = 0u; j < 7u; ++j) {
        if (j < source.count && j != target) {
            const uint er = eff_base + 12u * source.rows[j];
            src_grp[j] = word(p, er + 1u);
            src_m3[j] = word(p, er + 3u);
            src_m4[j] = word(p, er + 4u);
        } else {
            src_grp[j] = P3_NONE;
            src_m3[j] = 0u;
            src_m4[j] = 0u;
        }
        if (j < prior.count) {
            const uint er = eff_base + 12u * prior.rows[j];
            pri_grp[j] = word(p, er + 1u);
            pri_m3[j] = word(p, er + 3u);
            pri_m4[j] = word(p, er + 4u);
        } else {
            pri_grp[j] = P3_NONE;
            pri_m3[j] = 0u;
            pri_m4[j] = 0u;
        }
    }

    const uint bucket_id = is_stage
        ? (special * 2u + bonus)
        : (column == 1u ? (4u + alternate * 2u + special) : (8u + alternate * 2u + special));
    const FastEffect* __restrict__ list = p.accel->buckets + p.accel->bucket_off[bucket_id];
    const uint len = p.accel->bucket_len[bucket_id];
    if (len == 0u) return P3_NONE;

    auto is_eligible = [&](const FastEffect& e) -> bool {
        if ((cat_avail_mask & (1u << e.cat)) == 0u) return false;
        if (static_cast<uint>(e.id) == old_id) return false;
        const uint grp = e.group;
        const uint m3 = e.m3;
        const uint m4 = e.m4;
        #pragma unroll
        for (uint j = 0u; j < 7u; ++j) {
            if (j < source.count && j != target) {
                if (grp == src_grp[j] || (m3 & src_m3[j]) != 0u || (m4 & src_m4[j]) != 0u) return false;
            }
            if (j < prior.count) {
                if (grp == pri_grp[j] || (m3 & pri_m3[j]) != 0u || (m4 & pri_m4[j]) != 0u) return false;
            }
        }
        return true;
    };

    uint sum = 0u;
    if (len <= 512u) {
        uint32_t elig[16] = {};
        for (uint i = 0u; i < len; ++i) {
            const FastEffect e = list[i];
            if (is_eligible(e)) {
                sum += e.weight;
                elig[i >> 5] |= (1u << (i & 31u));
            }
        }
        if (sum == 0u) return P3_NONE;
        uint ticket = index_u16(next_u16(rng), sum + 1u);
        const uint words_n = (len + 31u) >> 5;
        for (uint w = 0u; w < words_n; ++w) {
            uint32_t bits = elig[w];
            while (bits != 0u) {
                const uint b = __ffs(bits) - 1u;
                bits &= bits - 1u;
                const uint idx = (w << 5) | b;
                const FastEffect e = list[idx];
                if (ticket <= e.weight) return e.row;
                ticket -= e.weight;
            }
        }
        return P3_NONE;
    }

    for (uint i = 0u; i < len; ++i) {
        const FastEffect e = list[i];
        if (is_eligible(e)) sum += e.weight;
    }
    if (sum == 0u) return P3_NONE;
    uint ticket = index_u16(next_u16(rng), sum + 1u);
    for (uint i = 0u; i < len; ++i) {
        const FastEffect e = list[i];
        if (!is_eligible(e)) continue;
        if (ticket <= e.weight) return e.row;
        ticket -= e.weight;
    }
    return P3_NONE;
}

__device__ __forceinline__ bool stage_slots(Plan p, uint grace, uint& rng, Slots& slots, bool& is_mp, bool& early_reject) {
    const uint n = cfg(p, 0u);
    const uint reserved = uint(grace != P3_NONE);
    const uint marked = promotion_mask(p, reserved, rng);
    Slots empty_prior;
    empty_prior.count = 0u;
    #pragma unroll
    for (uint i = 0u; i < 7u; ++i) { empty_prior.rows[i] = 0u; empty_prior.meta[i] = 0u; }
    const uint stage_table = cfg(p, 13u);
    const bool is_calamity = (word(p, 3u) == 0xd523u);
    const bool has_primary_lookup = (sec_count(p, 5u) != 0u);
    const uint primary_base = has_primary_lookup ? sec_off(p, 5u) : 0u;
    const uint plan_flags = word(p, 13u);
    const bool early_primary = ((plan_flags & P3_TOTAL_AUXILIARY) != 0u) && ((p.accel->flags & 32u) != 0u);
    is_mp = false;
    early_reject = false;

    for (uint i = 0u; i < n - reserved; ++i) {
        uint bonus = (marked >> i) & 1u;
        const uint special = uint(is_calamity && i == 1u);
        uint row = P3_NONE;
        if (i == 0u && has_primary_lookup) {
            const uint draw = next_u16(rng);
            if (early_primary) {
                const uint w = __ldg(p.accel->r4_primary_ok + bonus * 2048u + (draw >> 5));
                if (((w >> (draw & 31u)) & 1u) == 0u) {
                    early_reject = true;
                    return true;
                }
            }
            const uint id = word(p, primary_base + 65536u * bonus + draw);
            row = find_effect(p, id);
        } else {
            for (uint attempt = 0u; attempt <= 1u; ++attempt) {
                row = draw_effect(p, slots, empty_prior, P3_NONE, special, bonus, 0u, 0u, P3_NONE, rng);
                if (row != P3_NONE || bonus == 0u) break;
                bonus = 0u;
            }
        }
        if (row == P3_NONE) return false;
        const uint roll = roll_percent(p, stage_table, rng);
        set_slot(slots, i, make_slot(p, row, roll, i, 0u, false));
        ++slots.count;
    }
    const uint rarity = word(p, 6u);
    if ((word(p, 13u) & P3_MASTERPIECE_CHECK) != 0u) {
        const uint rev = word(p, 2u);
        const bool eligible = (rarity == 3u) || (rarity == 4u && rev == 2u && reserved != 0u);
        if (eligible) {
            const uint mp_cut = cfg(p, 15u) & 0xFFFFu;
            is_mp = index_u16(next_u16(rng), 10000u) < mp_cut;
        }
        if (is_mp) {
            const uint row = find_effect(p, 1u);
            if (row == P3_NONE) return false;
            set_slot(slots, slots.count, make_slot(p, row, 0u, slots.count, 0x80u, false));
            ++slots.count;
        } else if (reserved != 0u) {
            const uint row = find_effect(p, grace);
            if (row == P3_NONE) return false;
            set_slot(slots, slots.count, make_slot(p, row, 0u, slots.count, 2u, false));
            ++slots.count;
        }
    } else {
        if (reserved != 0u) {
            const uint row = find_effect(p, grace);
            if (row == P3_NONE) return false;
            set_slot(slots, slots.count, make_slot(p, row, 0u, slots.count, 2u, false));
            ++slots.count;
        }
        if (rarity == 3u) {
            const uint row = find_effect(p, 1u);
            if (row == P3_NONE) return false;
            set_slot(slots, slots.count, make_slot(p, row, 0u, slots.count, 0x84u, false));
            ++slots.count;
            is_mp = true;
        }
    }
    return true;
}

__device__ __forceinline__ P3Slot replace_slot(
    Plan p,
    const P3Record& r,
    const Slots& slots,
    const Slots& prior,
    uint target,
    bool fill,
    uint counter,
    uint grade) {
    const uint d = r.seed & 0x0fffffffu;
    uint rng = d + counter + grade * counter * (d >> 16) + 7u * (target << 16);
    #pragma unroll
    for (uint i = 0u; i < 7u; ++i) {
        if (i < slots.count) {
            rng += effect_id_of(p, slots.rows[i]) * min(slots.meta[i] & 255u, 100u);
        }
    }
    const uint advance = (target + counter) & 31u;
    for (uint i = 0u; i < advance; ++i) next_u16(rng);
    if (target < slots.count) {
        const uint cat_base = sec_off(p, 7u);
        const uint cat_count = sec_count(p, 7u);
        for (uint i = 0u; i < cat_count; ++i) {
            const uint crow = cat_base + 11u * i;
            const uint cat = word(p, crow);
            const uint alloc_cap = word(p, crow + 2u);
            uint used = 0u;
            #pragma unroll
            for (uint j = 0u; j < 7u; ++j) {
                if (j >= slots.count || j == target) continue;
                if ((slots.meta[j] & 0x30000u) != 0u) continue;
                if (((slots.meta[j] >> 8) & 63u) == cat) ++used;
            }
            if (used < alloc_cap) {
                next_u16(rng);
                break;
            }
        }
    }
    const uint old_id = (target < slots.count) ? effect_id_of(p, read_slot(slots, target).row) : P3_NONE;
    const uint alternate = sec_at(p, 9u, r.mode, 7u);
    const uint special = uint(word(p, 3u) == 0xd523u && target == 1u && target < slots.count);
    const uint row = draw_effect(p, slots, prior, target, special, 0u, fill ? 2u : 1u, alternate, old_id, rng);
    if (row == P3_NONE) return {P3_NONE, 0u};
    const uint roll = roll_percent(p, cfg(p, fill ? 14u : 13u), rng);
    return make_slot(p, row, roll, target, 0u, fill);
}

__device__ __forceinline__ bool finalize_slots(Plan p, const P3Record& r, Slots& slots) {
    const uint rarity = word(p, 6u);
    Slots prior;
    prior.count = 0u;
    #pragma unroll
    for (uint i = 0u; i < 7u; ++i) { prior.rows[i] = 0u; prior.meta[i] = 0u; }
    for (uint i = 0u; i < slots.count; ++i) {
        const P3Slot old = read_slot(slots, i);
        if ((old.metadata & 0x24000u) != 0u || effect_id_of(p, old.row) == 1u) continue;
        const P3Slot cand = replace_slot(p, r, slots, prior, i, false, 0u, rarity);
        if (cand.row == P3_NONE) return false;
        set_slot(prior, prior.count, cand);
        ++prior.count;
        if (sec_at(p, 6u, old.row, 1u) != 0u && (old.metadata & 0x64000u) == 0u &&
            (cand.metadata & 0x40000u) != 0u) {
            set_slot(slots, i, cand);
            break;
        }
    }
    if (rarity == 4u) {
        uint occupied = 0u;
        bool placeholder = false;
        #pragma unroll
        for (uint i = 0u; i < 7u; ++i) {
            if (i >= slots.count) continue;
            if (sec_at(p, 6u, slots.rows[i], 1u) == 0u) continue;
            ++occupied;
            if (effect_id_of(p, slots.rows[i]) == 1u) placeholder = true;
        }
        if (occupied < 6u && placeholder) {
            prior.count = 0u;
            if ((word(p, 13u) & P3_MASTERPIECE_CHECK) != 0u) {
                for (uint i = 0u; i < slots.count; ++i) {
                    const P3Slot old = read_slot(slots, i);
                    if ((old.metadata & 0x24000u) != 0u || effect_id_of(p, old.row) == 1u) continue;
                    const P3Slot cand = replace_slot(p, r, slots, prior, i, true, 0u, 5u);
                    if (cand.row == P3_NONE) return false;
                    set_slot(prior, prior.count, cand);
                    ++prior.count;
                }
            }
            const P3Slot cand = replace_slot(p, r, slots, prior, occupied, true, 0u, 5u);
            if (cand.row == P3_NONE || slots.count >= 7u) return false;
            set_slot(slots, slots.count, cand);
            ++slots.count;
        }
    }
    return true;
}

__device__ __forceinline__ bool apply_r5_revision(Plan p, const P3Record& r, Slots& slots) {
    if (slots.count != 6u) return false;
    const uint attempts = painting_attempts(p, r.seed);
    if (attempts == 0u) return false;
    Slots empty_prior;
    empty_prior.count = 0u;
    #pragma unroll
    for (uint i = 0u; i < 7u; ++i) { empty_prior.rows[i] = 0u; empty_prior.meta[i] = 0u; }
    const P3Slot painted = replace_slot(p, r, slots, empty_prior, slots.count, true, attempts, 5u);
    if (painted.row == P3_NONE) return false;
    uint insert_at = slots.count;
    #pragma unroll
    for (uint i = 0u; i < 6u; ++i) {
        if (insert_at == slots.count && (slots.meta[i] & 0x20000u) != 0u) insert_at = i;
    }
    #pragma unroll
    for (uint i = 6u; i > 0u; --i) {
        if (i > insert_at && i <= slots.count) {
            set_slot(slots, i, read_slot(slots, i - 1u));
        }
    }
    set_slot(slots, insert_at, painted);
    ++slots.count;
    return true;
}

__device__ __forceinline__ bool apply_r4_mp_upgrade(Plan p, const P3Record& r, uint mp_grace, Slots& slots) {
    const uint d = r.seed & 0x0fffffffu;
    uint rng = ((d + 5u) << 16) + 5u + (d >> 16);
    Slots up;
    up.count = 0u;
    #pragma unroll
    for (uint i = 0u; i < 7u; ++i) { up.rows[i] = 0u; up.meta[i] = 0u; }
    for (uint i = 0u; i < slots.count; ++i) {
        P3Slot s = read_slot(slots, i);
        if (effect_id_of(p, s.row) == 1u) continue;
        const uint old_roll = s.metadata & 255u;
        const uint new_roll = roll_percent(p, cfg(p, 14u), rng);
        if (new_roll > old_roll) {
            s.metadata = (s.metadata & ~255u) | new_roll;
        }
        set_slot(up, up.count, s);
        ++up.count;
    }
    const uint g_row = find_effect(p, mp_grace);
    if (g_row == P3_NONE || up.count >= 7u) return false;
    set_slot(up, up.count, make_slot(p, g_row, 0u, up.count, 0x82u, false));
    ++up.count;
    slots = up;
    return true;
}

__device__ __forceinline__ bool effect_alt_matches(Plan p, uint g, uint id, uint roll) {
    const uint alt_base = sec_off(p, 17u) + 3u * word(p, g + 2u);
    const uint alt_n = word(p, g + 3u);
    for (uint i = 0u; i < alt_n; ++i) {
        const uint a = alt_base + 3u * i;
        if (word(p, a) == id && roll >= word(p, a + 1u)) return true;
    }
    return false;
}

__device__ __forceinline__ bool effects_match(Plan p, const Slots& slots) {
    const uint g_count = sec_count(p, 16u);
    bool has_primary = false;
    for (uint i = 0u; i < g_count; ++i) {
        if (sec_at(p, 16u, i, 0u) == 2u) { has_primary = true; break; }
    }
    uint slot_ids[7];
    uint first = P3_NONE;
    bool has_star = false;
    #pragma unroll
    for (uint i = 0u; i < 7u; ++i) {
        if (i < slots.count) {
            const uint id = effect_id_of(p, slots.rows[i]);
            slot_ids[i] = id;
            if ((slots.meta[i] & 0x20000u) == 0u && id != 1u && id != P3_NONE) {
                if (first == P3_NONE) first = i;
                has_star = has_star || (slots.meta[i] & 0x40000u) != 0u;
            }
        } else {
            slot_ids[i] = P3_NONE;
        }
    }
    if ((word(p, 13u) & 2u) != 0u && !has_star) return false;
    uint masks[7] = {};
    uint occ_count = 0u;
    for (uint i = 0u; i < g_count; ++i) {
        const uint g = sec_row(p, 16u, i);
        const uint kind = word(p, g);
        if (kind != 2u && kind != 3u && kind != 9u && kind != 11u) continue;
        const uint scope = word(p, g + 1u);
        uint matches = 0u;
        #pragma unroll
        for (uint j = 0u; j < 7u; ++j) {
            if (j >= slots.count) continue;
            const uint id = slot_ids[j];
            if (kind == 2u && j != first) continue;
            if (kind == 3u && ((has_primary && j == first) ||
                (slots.meta[j] & 0x20000u) != 0u || id == 1u)) continue;
            if (kind == 11u && has_primary && j == 0u) continue;
            if (kind == 9u && ((scope == 1u && j != 0u) || (scope == 2u && j == 0u))) continue;
            if (effect_alt_matches(p, g, id, slots.meta[j] & 255u)) matches |= (1u << j);
        }
        if (matches == 0u) return false;
        if (kind == 9u) {
            if (occ_count >= slots.count) return false;
            #pragma unroll
            for (uint m = 0u; m < 7u; ++m) {
                if (m == occ_count) masks[m] = matches;
            }
            ++occ_count;
        }
    }
    if (occ_count == 0u) return true;
    uint r0 = 1u, r1 = 0u, r2 = 0u, r3 = 0u;
    const uint limit = 1u << slots.count;
    for (uint g = 0u; g < occ_count; ++g) {
        uint gm = 0u;
        #pragma unroll
        for (uint m = 0u; m < 7u; ++m) {
            if (m == g) gm = masks[m];
        }
        uint n0 = 0u, n1 = 0u, n2 = 0u, n3 = 0u;
        for (uint mask = 0u; mask < limit; ++mask) {
            const uint rw = mask >> 5;
            const uint rb = 1u << (mask & 31u);
            const uint active = (rw == 0u) ? r0 : (rw == 1u) ? r1 : (rw == 2u) ? r2 : r3;
            if ((active & rb) == 0u) continue;
            uint avail = gm & ~mask;
            while (avail != 0u) {
                const uint bit = avail & (~avail + 1u);
                avail ^= bit;
                const uint to = mask | bit;
                const uint tw = to >> 5;
                const uint tb = 1u << (to & 31u);
                if (tw == 0u) n0 |= tb;
                else if (tw == 1u) n1 |= tb;
                else if (tw == 2u) n2 |= tb;
                else n3 |= tb;
            }
        }
        r0 = n0; r1 = n1; r2 = n2; r3 = n3;
    }
    return (r0 | r1 | r2 | r3) != 0u;
}

__device__ __forceinline__ void eval_effects(Plan p, P3Record& r, bool filtering) {
    uint rng = r.seed;
    uint grace = P3_NONE;
    uint mp_grace = P3_NONE;
    uint draw1 = 0u;
    const uint plan_flags = word(p, 13u);
    const bool has_grace = (plan_flags & 1u) != 0u;
    const bool has_mp_upgrade = (plan_flags & P3_MASTERPIECE_UPGRADE) != 0u;
    if (has_grace) {
        draw1 = next_u16(rng);
        const uint raw = word(p, sec_off(p, 4u) + draw1);
        if (has_mp_upgrade) {
            grace = raw & 0xFFFFu;
            mp_grace = raw >> 16;
        } else {
            grace = raw;
        }
    } else if (has_mp_upgrade) {
        uint tmp = r.seed;
        draw1 = next_u16(tmp);
        mp_grace = word(p, sec_off(p, 4u) + draw1);
    }

    const bool has_cur_g = (p.accel->flags & 2u) != 0u;
    const bool has_mp_g = (p.accel->flags & 4u) != 0u;
    const bool cur_g_ok = has_cur_g && has_grace &&
        ((__ldg(p.accel->cur_grace_ok + (draw1 >> 5)) >> (draw1 & 31u)) & 1u) != 0u;
    const bool mp_g_ok = has_mp_g && has_mp_upgrade &&
        ((__ldg(p.accel->mp_grace_ok + (draw1 >> 5)) >> (draw1 & 31u)) & 1u) != 0u;

    const bool total_aux = (plan_flags & P3_TOTAL_AUXILIARY) != 0u;
    const bool has_non_grace_cheap = (p.accel->flags & 1u) != 0u;
    if (total_aux && (has_cur_g || has_mp_g) && !cur_g_ok && !mp_g_ok) return;

    bool ctx_resolved = false;
    if (!total_aux || has_non_grace_cheap) {
        if (!resolve_context(p, r.seed | word(p, 9u), r)) {
            r.flags |= P3_FAULT;
            return;
        }
        ctx_resolved = true;
        if (total_aux && !cheap_non_grace_fast(p, r)) return;
    }

    Slots slots;
    slots.count = 0u;
    #pragma unroll
    for (uint i = 0u; i < 7u; ++i) { slots.rows[i] = 0u; slots.meta[i] = 0u; }
    bool is_mp = false;
    bool early_reject = false;
    if (!stage_slots(p, grace, rng, slots, is_mp, early_reject)) { r.flags |= P3_FAULT; return; }
    if (early_reject) return;
    if (!ctx_resolved) {
        if (!resolve_context(p, r.seed | word(p, 9u), r)) {
            r.flags |= P3_FAULT;
            return;
        }
    }
    const uint stage_len = slots.count;
    const uint rarity = word(p, 6u);
    if (rarity == 4u || (plan_flags & P3_FIRST_CLEAR_REVEAL) != 0u) {
        if (!finalize_slots(p, r, slots)) { r.flags |= P3_FAULT; return; }
    }
    if ((plan_flags & P3_R5_REVISION) != 0u) {
        if (!apply_r5_revision(p, r, slots)) { r.flags |= P3_FAULT; return; }
    }
    if (!cheap_non_grace_fast(p, r)) return;
    bool finished_ok = false;
    if (is_mp && has_mp_upgrade && mp_g_ok) {
        finished_ok = finishing_accepted(p, r.seed);
    }
    if (has_cur_g || has_mp_g) {
        const bool cur_valid = !is_mp && cur_g_ok;
        if (!cur_valid && !finished_ok) return;
    }
    r.flags |= P3_CHEAP;
    if (rarity == 4u && finished_ok && slots.count > stage_len) {
        if (!apply_r4_mp_upgrade(p, r, mp_grace, slots)) { r.flags |= P3_FAULT; return; }
    }
    if (effects_match(p, slots)) {
        r.flags |= P3_EFFECT;
        if ((plan_flags & P3_TOTAL_AUXILIARY) != 0u && (p.accel->flags & 8u) == 0u) {
            r.flags |= P3_ENEMY_RULE | P3_OCCURRENCE;
        }
    }
}

// --- Auxiliary evaluator ---

struct RosterCtx {
    uint difficulty;
    uint assembly;
    uint branch;
    uint bad;
    uint terrain_class;
    uint terrain_gate;
    uint kind;
    uint selector;
    uint skip;
};

struct WaveState {
    uint pool;
    uint special;
    uint common;
    uint local;
    float budget;
    uint highest;
};

struct Waves5 {
    WaveState wave[5];
    uint removed[5];
    uint removed_sib[5];
};

__device__ __forceinline__ WaveState read_wave(const Waves5& w, uint idx) {
    WaveState out = w.wave[0];
    #pragma unroll
    for (uint i = 1u; i < 5u; ++i) {
        if (i == idx) out = w.wave[i];
    }
    return out;
}

__device__ __forceinline__ void set_wave(Waves5& w, uint idx, const WaveState& val) {
    #pragma unroll
    for (uint i = 0u; i < 5u; ++i) {
        if (i == idx) w.wave[i] = val;
    }
}

__device__ __forceinline__ void set_removed(Waves5& w, uint idx, uint row, uint sib) {
    #pragma unroll
    for (uint i = 0u; i < 5u; ++i) {
        if (i == idx) { w.removed[i] = row; w.removed_sib[i] = sib; }
    }
}

template<bool WideBlocks>
struct BlockSet {
    uint bits[WideBlocks ? 32 : 2];
    bool any;
    __device__ __forceinline__ void init() {
        any = false;
        #pragma unroll
        for (uint i = 0u; i < (WideBlocks ? 32u : 2u); ++i) bits[i] = 0u;
    }
    __device__ __forceinline__ void mark(uint dense) {
        any = true;
        if constexpr (WideBlocks) {
            bits[dense >> 5] |= 1u << (dense & 31u);
        } else {
            if ((dense >> 5) == 0u) bits[0] |= 1u << (dense & 31u);
            else bits[1] |= 1u << (dense & 31u);
        }
    }
    __device__ __forceinline__ bool test(uint idx) const {
        if constexpr (WideBlocks) {
            return (bits[idx >> 5] & (1u << (idx & 31u))) != 0u;
        } else {
            const uint w = ((idx >> 5) == 0u) ? bits[0] : bits[1];
            return (w & (1u << (idx & 31u))) != 0u;
        }
    }
};

__device__ __forceinline__ uint roster_pool(Plan p, const RosterCtx& c, uint i) {
    const uint e = sec_off(p, 11u) + 8u * i;
    const uint attrs = word(p, e + 6u);
    const uint role = (attrs >> 16) & 255u;
    const bool rare = (role == 4u || role == 5u);
    if ((word(p, e + 5u) & c.difficulty) == 0u ||
        (word(p, e + 4u) & c.bad) != 0u ||
        (word(p, e) == 0xbb7a1u && (c.assembly & 0x10000000u) == 0u)) return 0u;
    if (c.selector != 0u && !rare) {
        if (((attrs >> 8) & 255u) != c.selector) return 0u;
    } else {
        const uint terrain = attrs >> 24;
        if (c.terrain_gate != 0u && terrain != 0u && terrain != c.terrain_class) return 0u;
        const uint traits = word(p, sec_off(p, 12u) + i);
        const bool kind = (traits & 1u) != 0u ? (traits & 2u) != 0u : (c.kind != 0u);
        if ((c.kind != 0u && !kind) || (c.kind == 0u && kind && !rare)) return 0u;
    }
    if (rare) return role == 4u ? 2u : 4u;
    return 1u | ((role == 0u || role == 2u) ? 8u : 16u);
}

__device__ __forceinline__ bool enemy_available(
    Plan p, const RosterCtx& c, const Waves5& waves, uint step, uint pool, uint i, uint& attrs_out) {
    if ((roster_pool(p, c, i) & pool) == 0u) return false;
    attrs_out = word(p, sec_off(p, 11u) + 8u * i + 6u);
    if (c.branch == 0u) {
        const uint sa = attrs_out & 255u;
        #pragma unroll
        for (uint j = 0u; j < 5u; ++j) {
            if (j >= step) break;
            const uint old = waves.removed[j];
            if (old != P3_NONE && (i == old || (sa != 0u && sa == waves.removed_sib[j]))) return false;
        }
    }
    return true;
}

__device__ __forceinline__ uint pick_enemy(
    Plan p, const RosterCtx& c, const Waves5& waves, uint step, const WaveState& wave,
    uint ticket, bool ordinal_from_rng, uint& local) {
    const uint enemy_base = sec_off(p, 11u);
    const uint enemy_count = sec_count(p, 11u);

    // Precompute sibling substitution list for wave.common once per pick_enemy call
    // to eliminate the O(N^2) rescan in the baseline device evaluator.
    const bool has_common = (wave.common != P3_NONE);
    uint common_sa = 0u;
    uint sib_count = 0u;
    bool sib_overflow = false;
    uint16_t sibs[32];
    if (has_common) {
        common_sa = word(p, enemy_base + 8u * wave.common + 6u) & 255u;
        if (common_sa != 0u) {
            for (uint k = 0u; k < enemy_count; ++k) {
                if (k == wave.common) continue;
                if ((word(p, enemy_base + 8u * k + 6u) & 255u) != common_sa) continue;
                if ((roster_pool(p, c, k) & 1u) == 0u) continue;
                if (sib_count < 32u) {
                    sibs[sib_count++] = static_cast<uint16_t>(k);
                } else {
                    sib_overflow = true;
                    break;
                }
            }
        }
    }

    float best = 0.0f;
    uint ties = 0u;
    uint result = P3_NONE;
    for (uint phase = 0u; phase < 2u; ++phase) {
        uint sib_pos = 0u;
        uint cycle = P3_NONE;
        for (uint i = 0u; i < enemy_count; ++i) {
            uint attrs = 0u;
            if (!enemy_available(p, c, waves, step, wave.pool, i, attrs)) continue;
            uint row = i;
            if (has_common) {
                const uint role = (attrs >> 16) & 255u;
                if (role == 0u || role == 2u) {
                    if (!sib_overflow) {
                        if (sib_count != 0u) {
                            row = (sib_pos == 0u) ? wave.common : static_cast<uint>(sibs[sib_pos - 1u]);
                            sib_pos = (sib_pos == sib_count) ? 0u : (sib_pos + 1u);
                        } else {
                            row = wave.common;
                        }
                    } else {
                        uint picked = wave.common;
                        if (cycle == P3_NONE) {
                            cycle = 0u;
                        } else {
                            bool found_sib = false;
                            for (; cycle < enemy_count; ++cycle) {
                                if (cycle != wave.common &&
                                    (word(p, enemy_base + 8u * cycle + 6u) & 255u) == common_sa &&
                                    (roster_pool(p, c, cycle) & 1u) != 0u) {
                                    picked = cycle++;
                                    found_sib = true;
                                    break;
                                }
                            }
                            if (!found_sib) cycle = 0u;
                        }
                        row = picked;
                    }
                }
            }
            const float cost = fbits(word(p, enemy_base + 8u * row + 1u));
            if (cost > wave.budget) continue;
            if (phase == 0u) {
                if (wave.highest != 0u) {
                    if (cost < best) continue;
                    if (cost > best) { best = cost; ties = 0u; }
                }
                ++ties;
            } else if (wave.highest == 0u || cost == best) {
                if (ticket == 0u) { result = row; break; }
                --ticket;
            }
        }
        if (phase == 0u) {
            if (ties == 0u) break;
            if (ordinal_from_rng) ticket = next_u16(local);
            ticket %= ties;
        }
    }
    return result;
}

__device__ __forceinline__ WaveState build_wave(
    Plan p, const RosterCtx& c, const Waves5& waves, uint step, float budget, uint& parent) {
    WaveState wave{1u, P3_NONE, P3_NONE, 0u, budget, 0u};
    const uint enemy_count = sec_count(p, 11u);
    if (c.branch == 0u) {
        bool five = false;
        uint dummy_attrs = 0u;
        for (uint i = 0u; i < enemy_count; ++i) {
            if (enemy_available(p, c, waves, step, 4u, i, dummy_attrs)) { five = true; break; }
        }
        if (five && step != 0u) five = index_u16(next_u16(parent), 10000u) >= cfg(p, 8u);
        wave.pool = five ? 4u : 2u;
        wave.highest = 1u;
    } else if (c.branch == 1u && step == 0u) {
        wave.pool = 4u;
        wave.highest = 1u;
    } else if (c.skip == 0u) {
        for (uint pick = 0u; pick < 2u; ++pick) {
            wave.pool = (pick == 0u) ? 16u : 8u;
            const uint ticket = next_u16(parent);
            uint unused = 0u;
            const uint row = pick_enemy(p, c, waves, step, wave, ticket, false, unused);
            if (pick == 0u && row != P3_NONE) {
                wave.special = row;
                wave.budget = fsub(wave.budget, fbits(sec_at(p, 11u, row, 1u)));
            }
            if (pick == 1u) wave.common = row;
        }
        wave.pool = 1u;
    }
    wave.local = next_u16(parent);
    return wave;
}

template<bool WideBlocks>
__device__ __forceinline__ bool is_blocked(Plan p, const BlockSet<WideBlocks>& blocked, uint key) {
    if (!blocked.any) return false;
    const uint base = sec_off(p, 14u);
    uint lo = 0u, hi = sec_count(p, 14u);
    while (lo < hi) {
        const uint mid = lo + (hi - lo) / 2u;
        if (word(p, base + mid) < key) lo = mid + 1u;
        else hi = mid;
    }
    if (lo >= sec_count(p, 14u) || word(p, base + lo) != key) return false;
    return blocked.test(lo);
}

template<bool WideBlocks>
__device__ __forceinline__ bool allow_rule(
    Plan p, const BlockSet<WideBlocks>& blocked, const uint picks_row[3], uint attempt,
    uint i, uint mode, float remaining, float budget) {
    const uint rule_base = sec_off(p, 13u);
    const uint r = rule_base + 7u * i;
    const uint w = word(p, r + 2u);
    const uint flags = word(p, r + 3u);
    if (w == 0u || !(flags & 1u) || ((flags & 14u) != 0u && (flags & mode) == 0u)) return false;
    const uint key = word(p, r);
    if (is_blocked(p, blocked, key)) return false;
    for (uint j = 0u; j < attempt; ++j) {
        const uint old = rule_base + 7u * picks_row[j];
        if (word(p, old) == key) return false;
        if (key == 0u) continue;
        const uint active = word(p, r + 6u);
        const uint old4 = word(p, old + 4u);
        const uint old5 = word(p, old + 5u);
        if ((active & 1u) != 0u) {
            const uint g = word(p, r + 4u);
            if (g == old4 || g == old5) return false;
        }
        if ((active & 2u) != 0u) {
            const uint g = word(p, r + 5u);
            if (g == old4 || g == old5) return false;
        }
    }
    const float cost = fbits(word(p, r + 1u));
    if (attempt == 1u) {
        const float delta = fsub(remaining, budget);
        if ((delta < 0.0f && cost >= 0.0f) || (delta > 0.0f && cost <= 0.0f)) return false;
    } else if (attempt == 2u) {
        if ((remaining < 0.0f && cost > 0.0f) || (remaining > 0.0f && cost < 0.0f)) return false;
        if (remaining != 0.0f && fabs32(cost) > fabs32(remaining)) return false;
    }
    return true;
}

template<bool WideBlocks>
__device__ __forceinline__ uint eval_rules(
    Plan p, const P3Record& r, const BlockSet<WideBlocks>& blocked, uint picks_row[3]) {
    uint rng = r.seed;
    const uint rev = word(p, 2u);
    const uint flags = word(p, 9u);
    uint mode = 0u;
    if ((flags & 0x20000000u) != 0u) mode = 8u;
    else if ((flags & 0x10000000u) != 0u) mode = 4u;
    else if (word(p, 5u) == 4u) mode = 2u;
    const float budget = float(1u + index_u16(next_u16(rng), 5u));
    float remaining = budget;
    uint count = 0u;
    const uint rule_base = sec_off(p, 13u);
    const uint rule_count = sec_count(p, 13u);
    for (uint attempt = 0u; attempt < 3u; ++attempt) {
        float best = (remaining == 0.0f) ? fbits(0x7f7fffffu) : 0.0f;
        uint total = 0u, ticket = 0u, chosen = P3_NONE;
        for (uint phase = 0u; phase < 2u; ++phase) {
            for (uint i = 0u; i < rule_count; ++i) {
                if (!allow_rule(p, blocked, picks_row, attempt, i, mode, remaining, budget)) continue;
                const uint rrow = rule_base + 7u * i;
                const uint w = word(p, rrow + 2u);
                const float cost = fabs32(fbits(word(p, rrow + 1u)));
                if (attempt == 2u) {
                    if (phase == 0u) {
                        if (remaining == 0.0f ? cost > best : cost < best) continue;
                        if (cost != best) { best = cost; total = 0u; }
                    } else if (cost != best) continue;
                }
                if (phase == 0u) {
                    total += w;
                } else {
                    if (ticket < w) { chosen = i; break; }
                    ticket -= w;
                }
            }
            if (phase == 0u) {
                if (total == 0u) break;
                ticket = rule_ticket(rng, rev, total);
            }
        }
        if (chosen == P3_NONE) break;
        if (count == 0u) picks_row[0] = chosen;
        else if (count == 1u) picks_row[1] = chosen;
        else picks_row[2] = chosen;
        ++count;
        remaining = fsub(remaining, fbits(word(p, rule_base + 7u * chosen + 1u)));
        if (rev == 1u && remaining == 0.0f) break;
    }
    return count;
}

template<bool WideBlocks>
__device__ __forceinline__ void observe_enemy(
    Plan p, uint row, P3Observe& obs, BlockSet<WideBlocks>& blocked) {
    if (obs.phase == 0u) {
        const uint dense = sec_at(p, 11u, row, 3u);
        if (dense != P3_NONE) blocked.mark(dense);
        return;
    }
    const uint key = sec_at(p, 11u, row, 0u);
    if (obs.phase == 1u) {
        if (obs.found || (sec_at(p, 12u, row, 0u) & 4u) == 0u) return;
        if (index_u16(next_u16(obs.wraith), 10000u) <= cfg(p, 12u)) {
            obs.found = 1u;
            obs.possessed = key;
        }
        return;
    }
    const uint g = sec_row(p, 16u, obs.group);
    const uint kind = word(p, g);
    const uint alt_base = sec_off(p, 17u) + 3u * word(p, g + 2u);
    const uint alt_n = word(p, g + 3u);
    for (uint i = 0u; i < alt_n; ++i) {
        const uint a = alt_base + 3u * i;
        if (key == word(p, a) && (kind == 7u || (word(p, a + 2u) & 255u) == 0u)) {
            obs.found = 1u;
        }
    }
}

__device__ __forceinline__ void advance_positions(Plan p, uint terrain, uint waves, uint& parent) {
    const uint pos_base = sec_off(p, 15u);
    const uint pos_count = sec_count(p, 15u);
    for (uint wave = 0u; wave < waves; ++wave) {
        for (uint slot = 0u; slot < 6u; ++slot) {
            uint n = 0u;
            for (uint i = 0u; i < pos_count; ++i) {
                const uint r = pos_base + 4u * i;
                if (word(p, r) == terrain && word(p, r + 2u) != 0u &&
                    (wave != 0u || word(p, r + 3u) == 0u) && (word(p, r + 1u) & (1u << slot))) {
                    ++n;
                }
            }
            if (n > 1u) next_u16(parent);
        }
    }
}

template<bool WideBlocks>
__device__ __forceinline__ void eval_auxiliary(Plan p, P3Record& r) {
    if ((r.flags & P3_PIVOT_REJECT) != 0u) return;
    if ((word(p, 13u) & P3_TOTAL_AUXILIARY) != 0u && (r.flags & P3_EFFECT) == 0u) return;
    RosterCtx c;
    c.difficulty = 1u << (word(p, 5u) - 1u);
    c.assembly = word(p, 9u);
    c.branch = sec_at(p, 9u, r.mode, 1u);
    const uint terrain_row = sec_row(p, 10u, r.terrain);
    const uint terrain_id = word(p, terrain_row);
    c.bad = uint(word(p, terrain_row + 1u) != 0u) | ((word(p, terrain_row + 2u) & 3u) << 1);
    c.terrain_class = word(p, terrain_row + 3u);
    const uint seed = r.seed | c.assembly;
    uint descriptor = ((seed >> 3) & 0x1e3c78fu) | ((seed & 0xe1c387u) << 4);
    c.terrain_gate = uint(index_u16(next_u16(descriptor), 10000u) < cfg(p, 4u));
    c.kind = uint(index_u16(next_u16(descriptor), 10000u) < cfg(p, 5u));
    c.skip = uint(index_u16(next_u16(descriptor), 10000u) < cfg(p, 6u));
    c.selector = 0u;
    if (c.branch != 0u && cfg(p, 9u) != 0u) {
        if (index_u16(next_u16(descriptor), 10000u) < cfg(p, 7u)) {
            c.selector = cfg(p, 9u);
            if (c.branch == 2u) { c.terrain_gate = 0u; c.kind = 0u; }
        }
    }
    const uint mode_row = sec_row(p, 9u, r.mode);
    uint num_waves = 0u;
    while (num_waves < 5u && fbits(word(p, mode_row + num_waves + 2u)) > 0.0f) ++num_waves;
    const uint g_count = sec_count(p, 16u);
    bool use_occ = false;
    for (uint i = 0u; i < g_count; ++i) {
        if (sec_at(p, 16u, i, 0u) == 10u) { use_occ = true; break; }
    }

    Waves5 waves;
    #pragma unroll
    for (uint i = 0u; i < 5u; ++i) {
        waves.removed[i] = P3_NONE;
        waves.removed_sib[i] = 0u;
        waves.wave[i] = {0u, P3_NONE, P3_NONE, 0u, 0.0f, 0u};
    }
    BlockSet<WideBlocks> blocked;
    blocked.init();
    uint parent = r.seed;
    P3Observe obs{0u, 0u, 0u, 0u, P3_NONE};
    bool enemies_match = true;
    bool occ_match = true;
    const bool fast_enemies = !use_occ && ((p.accel->flags & 16u) != 0u);
    uint enemy_hit_mask = 0u;
    const uint phases = fast_enemies ? 1u : (2u + g_count);
    for (uint phase = 0u; phase < phases; ++phase) {
        obs.phase = phase;
        obs.found = 0u;
        if (phase == 1u) {
            if (!use_occ || (r.flags & P3_EFFECT) == 0u) continue;
            advance_positions(p, terrain_id, num_waves, parent);
            obs.wraith = parent;
        }
        if (phase >= 2u) {
            if ((r.flags & P3_EFFECT) == 0u) break;
            obs.group = phase - 2u;
            const uint g = sec_row(p, 16u, obs.group);
            const uint kind = word(p, g);
            if ((kind != 7u && kind != 10u) || (kind == 7u && use_occ)) continue;
            if (kind == 10u && obs.possessed != P3_NONE) {
                const uint alt_base = sec_off(p, 17u) + 3u * word(p, g + 2u);
                const uint alt_n = word(p, g + 3u);
                for (uint i = 0u; i < alt_n; ++i) {
                    if (word(p, alt_base + 3u * i) == obs.possessed) obs.found = 1u;
                }
            }
        }
        for (uint i = 0u; i < num_waves && !obs.found; ++i) {
            const uint idx = (c.branch == 2u || phase == 0u) ? i : (num_waves - 1u - i);
            WaveState wave;
            if (phase == 0u) {
                const uint b_idx = (c.branch == 2u) ? i : (num_waves - 1u - i);
                const float budget = fbits(word(p, mode_row + b_idx + 2u));
                wave = build_wave(p, c, waves, idx, budget, parent);
                set_wave(waves, idx, wave);
            } else {
                wave = read_wave(waves, idx);
            }
            if (wave.special != P3_NONE) {
                observe_enemy(p, wave.special, obs, blocked);
                if (fast_enemies && p.accel->enemy_target_mask != 0u) {
                    enemy_hit_mask |= __ldg(p.accel->enemy_grp_mask + wave.special);
                }
            }
            uint local = wave.local;
            for (uint draw = 0u; wave.budget > 0.0f && !obs.found; ++draw) {
                const uint row = pick_enemy(p, c, waves, idx, wave, 0u, true, local);
                if (row == P3_NONE) break;
                if (phase == 0u && c.branch == 0u) {
                    set_removed(waves, idx, row, sec_at(p, 11u, row, 6u) & 255u);
                }
                observe_enemy(p, row, obs, blocked);
                if (fast_enemies && p.accel->enemy_target_mask != 0u) {
                    enemy_hit_mask |= __ldg(p.accel->enemy_grp_mask + row);
                }
                if (wave.highest != 0u) break;
                const float next_budget = fsub(wave.budget, fbits(sec_at(p, 11u, row, 1u)));
                if (!(next_budget < wave.budget) || draw >= 65536u) {
                    r.flags |= P3_FAULT;
                    return;
                }
                wave.budget = next_budget;
            }
        }
        if (phase >= 2u && !obs.found) {
            if (sec_at(p, 16u, obs.group, 0u) == 7u) enemies_match = false;
            else occ_match = false;
        }
    }
    if (fast_enemies) {
        enemies_match = (enemy_hit_mask & p.accel->enemy_target_mask) == p.accel->enemy_target_mask;
    }
    uint picks_row[3] = {0u, 0u, 0u};
    const uint count = eval_rules(p, r, blocked, picks_row);
    if ((r.flags & P3_EFFECT) == 0u || !enemies_match) return;
    for (uint i = 0u; i < g_count; ++i) {
        if (sec_at(p, 16u, i, 0u) != 6u) continue;
        bool hit = false;
        for (uint j = 0u; j < count; ++j) {
            const uint key = sec_at(p, 13u, picks_row[j], 0u);
            if (key != 0u && group_contains(p, i, key)) hit = true;
        }
        if (!hit) return;
    }
    r.flags |= P3_ENEMY_RULE;
    if (occ_match) r.flags |= P3_OCCURRENCE;
}

} // namespace pc3_fast

// --- Optimized kernels (warp-aggregated compaction + 2-stage auxiliary index list) ---

__device__ __forceinline__ uint warp_atomic_reserve(uint* counter, bool keep) {
    const uint lane = threadIdx.x & 31u;
    const uint mask = __ballot_sync(0xffffffffu, keep);
    const uint total = __popc(mask);
    uint base = 0u;
    if (total != 0u) {
        const uint leader = __ffs(mask) - 1u;
        if (lane == leader) base = atomicAdd(counter, total);
        base = __shfl_sync(0xffffffffu, base, leader);
    }
    return base + __popc(mask & ((1u << lane) - 1u));
}

__global__ void pc3_cuda_enumerate(const uint* __restrict__ words,
                                   const pc3_fast::AccelHeader* __restrict__ accel,
                                   pc3::Dispatch d,
                                   const uint* __restrict__ seeds,
                                   P3Record* __restrict__ records,
                                   uint* __restrict__ compact) {
    const uint i = blockDim.x * blockIdx.x + threadIdx.x;
    uint seed = 0u;
    bool keep = false;
    if (i < d.count) {
        const pc3_fast::Plan plan{words, accel};
        seed = d.filtering ? __ldg(seeds + d.offset + i)
                           : pc3_fast::enumerate(plan, d.family, d.flat + i);
        keep = p3Natural(seed);
        if (keep && !d.filtering && ((__ldg(words + 13u) & P3_R4_PRIMARY_PIVOT) != 0u)) {
            keep = pc3_fast::r4_pivot_accepts_fast(plan, seed);
        }
    }
    const uint slot = warp_atomic_reserve(compact, keep);
    if (keep) {
        records[slot] = {seed, d.offset + i, P3_NATURAL, 0u, 0u};
    }
}

__global__ void pc3_cuda_effects(const uint* __restrict__ words,
                                 const pc3_fast::AccelHeader* __restrict__ accel,
                                 P3Record* __restrict__ records,
                                 uint* __restrict__ compact,
                                 uint* __restrict__ aux_indices,
                                 bool filtering,
                                 bool total_auxiliary,
                                 bool run_aux_stage) {
    const uint n = __ldg(compact);
    const uint stride = gridDim.x * blockDim.x;
    const uint limit = (n + 31u) & ~31u;
    for (uint i = blockDim.x * blockIdx.x + threadIdx.x; i < limit; i += stride) {
        bool run_aux = false;
        if (i < n) {
            P3Record r = records[i];
            pc3_fast::eval_effects({words, accel}, r, filtering);
            records[i] = r;
            run_aux = run_aux_stage && !(r.flags & P3_FAULT) && !(r.flags & P3_PIVOT_REJECT) &&
                      (!total_auxiliary || (r.flags & P3_EFFECT) != 0u);
        }
        if (run_aux_stage) {
            const uint slot = warp_atomic_reserve(compact + 1u, run_aux);
            if (run_aux) {
                aux_indices[slot] = i;
            }
        }
    }
}

template<bool WideBlocks>
__global__ void pc3_cuda_auxiliary(const uint* __restrict__ words,
                                   const pc3_fast::AccelHeader* __restrict__ accel,
                                   P3Record* __restrict__ records,
                                   const uint* __restrict__ compact,
                                   const uint* __restrict__ aux_indices) {
    const uint n = __ldg(compact + 1u);
    const uint stride = gridDim.x * blockDim.x;
    for (uint i = blockDim.x * blockIdx.x + threadIdx.x; i < n; i += stride) {
        const uint rec_idx = __ldg(aux_indices + i);
        P3Record r = records[rec_idx];
        pc3_fast::eval_auxiliary<WideBlocks>({words, accel}, r);
        records[rec_idx] = r;
    }
}

__global__ void pc3_cuda_finish(pc3::Dispatch d,
                                const P3Record* __restrict__ records,
                                const uint* __restrict__ compact,
                                uint* __restrict__ stats,
                                uint* __restrict__ output) {
    const uint n = __ldg(compact);
    const uint stride = gridDim.x * blockDim.x;
    const uint limit = (n + 31u) & ~31u;
    const uint lane = threadIdx.x & 31u;
    for (uint i = blockDim.x * blockIdx.x + threadIdx.x; i < limit; i += stride) {
        uint flags = 0u;
        uint offset = 0u;
        uint seed = 0u;
        const bool valid = (i < n);
        if (valid) {
            const P3Record r = records[i];
            flags = r.flags;
            offset = r.offset;
            seed = r.seed;
        }
        #pragma unroll
        for (uint bit = 0u; bit < 5u; ++bit) {
            const uint m = __ballot_sync(0xffffffffu, valid && ((flags & (1u << bit)) != 0u));
            if (lane == 0u && m != 0u) atomicAdd(stats + bit + 1u, __popc(m));
        }
        const bool is_fault = valid && ((flags & P3_FAULT) != 0u);
        if (is_fault) {
            atomicMax(stats + 6u, P3_NONE - offset);
        }
        const bool is_match = valid && !is_fault && ((flags & P3_MATCH) == P3_MATCH);
        const uint slot = warp_atomic_reserve(stats, is_match);
        if (is_match) {
            if (d.filtering) {
                output[offset] = 1u;
            } else if (slot < d.capacity) {
                output[2u * slot] = seed;
                output[2u * slot + 1u] = offset;
            }
        }
    }
}

__global__ void pc3_cuda_self_test(uint* output) {
    output[threadIdx.x] = p3SelfTestValue(threadIdx.x);
}

// --- Persistent per-device CUDA context state with LRU plan cache & pinned staging ---

inline void pc3_plan_digest(const uint* words, size_t count, uint64_t& lo, uint64_t& hi) noexcept {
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

inline bool pc3_is_fatal_context_error(cudaError_t err) noexcept {
    switch (err) {
        case cudaErrorECCUncorrectable:
        case cudaErrorContained:
        case cudaErrorIllegalAddress:
        case cudaErrorLaunchTimeout:
        case cudaErrorContextIsDestroyed:
        case cudaErrorAssert:
        case cudaErrorHardwareStackError:
        case cudaErrorIllegalInstruction:
        case cudaErrorMisalignedAddress:
        case cudaErrorInvalidAddressSpace:
        case cudaErrorInvalidPc:
        case cudaErrorLaunchFailure:
            return true;
        default:
            return false;
    }
}

template<typename T>
struct Pc3DevBuf {
    T* ptr = nullptr;
    size_t cap = 0;
    void reset() noexcept {
        if (ptr) {
            (void)cudaFree(ptr);
            ptr = nullptr;
        }
        cap = 0;
    }
    cudaError_t ensure(size_t need, size_t align_items = 1) noexcept {
        if (need <= cap) return cudaSuccess;
        reset();
        const size_t alloc = ((need + align_items - 1u) / align_items) * align_items;
        const cudaError_t err = cudaMalloc(&ptr, alloc * sizeof(T));
        if (err == cudaSuccess) cap = alloc;
        return err;
    }
};

template<typename T>
struct Pc3PinnedBuf {
    T* ptr = nullptr;
    size_t cap = 0;
    void reset() noexcept {
        if (ptr) {
            (void)cudaFreeHost(ptr);
            ptr = nullptr;
        }
        cap = 0;
    }
    cudaError_t ensure(size_t need, size_t align_items = 1) noexcept {
        if (need <= cap) return cudaSuccess;
        reset();
        const size_t alloc = ((need + align_items - 1u) / align_items) * align_items;
        const cudaError_t err = cudaMallocHost(&ptr, alloc * sizeof(T));
        if (err == cudaSuccess) cap = alloc;
        return err;
    }
};

inline pc3_fast::FastDiv pc3_make_fast_div(uint32_t d) noexcept {
    pc3_fast::FastDiv fd{d, 0u, 0u, 0u};
    if (d <= 1u) {
        fd.d = 1u;
        return fd;
    }
    if ((d & (d - 1u)) == 0u) {
        uint32_t shift = 0u;
        uint32_t v = d;
        while ((v & 1u) == 0u) { v >>= 1; ++shift; }
        fd.shift = shift;
        fd.is_pow2 = 1u;
        return fd;
    }
    uint32_t l = 1u;
    while ((1ull << l) < d) ++l;
    const uint64_t m_full = ((1ull << (32u + l)) / d) + 1ull;
    fd.magic = static_cast<uint32_t>(m_full - (1ull << 32u));
    fd.shift = l;
    return fd;
}

struct Pc3HostAccel {
    pc3_fast::AccelHeader header{};
    std::vector<uint16_t> id_to_row;
    std::vector<pc3_fast::FastEffect> buckets;
    std::vector<uint32_t> r4_primary_ok;
    std::vector<uint32_t> cur_grace_ok;
    std::vector<uint32_t> mp_grace_ok;
    std::vector<uint32_t> enemy_grp_mask;
};

inline bool pc3_host_group_contains(const pc3::Plan& plan, uint32_t group_idx, uint32_t key) noexcept {
    const uint32_t g = plan.offset(Pc3CriteriaGroups) + 4u * group_idx;
    const uint32_t alt_base = plan.offset(Pc3Alternatives) + 3u * plan.words[g + 2u];
    const uint32_t alt_n = plan.words[g + 3u];
    for (uint32_t i = 0u; i < alt_n; ++i) {
        if (plan.words[alt_base + 3u * i] == key) return true;
    }
    return false;
}

inline uint32_t pc3_build_host_accel(const pc3::Plan& plan, Pc3HostAccel& out) {
    out = Pc3HostAccel{};
    auto& h = out.header;
    const uint32_t plan_flags = plan.words[13];
    const uint32_t cfg_off = plan.offset(Pc3Config);
    if (plan.words[10] == 1u) {
        h.pivot_div = pc3_make_fast_div(plan.count(Pc3PivotWords));
    } else {
        h.pivot_div = pc3_make_fast_div(1u);
    }

    // Modes by branch (0..2).
    const uint32_t mode_off = plan.offset(Pc3Modes);
    const uint32_t mode_n = plan.count(Pc3Modes);
    for (uint32_t i = 0u; i < mode_n; ++i) {
        const uint32_t branch = plan.words[mode_off + 8u * i + 1u];
        if (branch >= 3u || i >= 256u || h.mode_count[branch] >= 32u) return Pc3Invalid;
        h.modes[branch][h.mode_count[branch]++] = static_cast<uint8_t>(i);
    }

    // Terrains by branch (0..2), matching p3TerrainAllowed exactly.
    const uint32_t terr_off = plan.offset(Pc3Terrain);
    const uint32_t terr_n = plan.count(Pc3Terrain);
    const uint32_t ng = plan.words[5];
    if (terr_n > 256u) return Pc3Invalid;
    for (uint32_t i = 0u; i < terr_n; ++i) {
        const uint32_t flags = plan.words[terr_off + 6u * i + 2u];
        if ((flags & 0x100u) != 0u) continue;
        if ((flags & 0x200u) != 0u && ng < 4u) continue;
        h.terrains[2][h.terrain_count[2]++] = static_cast<uint8_t>(i);
        if ((flags & 2u) == 0u) {
            h.terrains[0][h.terrain_count[0]++] = static_cast<uint8_t>(i);
            h.terrains[1][h.terrain_count[1]++] = static_cast<uint8_t>(i);
        }
    }

    // id_to_row LUT + 12 compact FastEffect buckets.
    const uint32_t eff_off = plan.offset(Pc3Effects);
    const uint32_t eff_n = plan.count(Pc3Effects);
    if (eff_n >= 65535u) return Pc3Invalid;
    const uint32_t fill_off = plan.offset(Pc3FillWeights);
    const uint32_t fill_n = plan.count(Pc3FillWeights);
    const uint32_t rev_off = plan.offset(Pc3RevealWeights);
    const uint32_t rev_n = plan.count(Pc3RevealWeights);

    out.id_to_row.assign(65536u, 0xFFFFu);
    std::vector<pc3_fast::FastEffect> bucket_vecs[12];
    for (uint32_t row = 0u; row < eff_n; ++row) {
        const uint32_t er = eff_off + 12u * row;
        const uint32_t id = plan.words[er];
        const uint32_t group = plan.words[er + 1u];
        const uint32_t cat = plan.words[er + 2u];
        const uint32_t m3 = plan.words[er + 3u];
        const uint32_t m4 = plan.words[er + 4u];
        const uint32_t f7 = plan.words[er + 7u];
        if (id >= 65536u || group >= 65536u || cat >= 32u) return Pc3Invalid;
        if (out.id_to_row[id] == 0xFFFFu) {
            out.id_to_row[id] = static_cast<uint16_t>(row);
        }
        const uint32_t bonus = f7 & 1u;
        const uint32_t special = (f7 >> 1) & 1u;
        const uint32_t w_stage = plan.words[er + 8u];
        const uint32_t w_rev0 = plan.words[er + 9u];
        const uint32_t w_rev1 = (rev_n != 0u) ? plan.words[rev_off + row] : 0u;
        const uint32_t w_fill0 = plan.words[er + 10u];
        const uint32_t w_fill1 = (fill_n != 0u) ? plan.words[fill_off + row] : 0u;
        auto push = [&](uint32_t b, uint32_t w) {
            if (w == 0u) return;
            bucket_vecs[b].push_back(pc3_fast::FastEffect{
                w, m3, m4,
                static_cast<uint16_t>(row),
                static_cast<uint16_t>(group),
                static_cast<uint16_t>(id),
                static_cast<uint8_t>(cat),
                0u
            });
        };
        push(special * 2u + bonus, w_stage);
        push(4u + special, w_rev0);
        push(6u + special, w_rev1);
        push(8u + special, w_fill0);
        push(10u + special, w_fill1);
    }
    size_t total_bucket_elems = 0u;
    for (uint32_t b = 0u; b < 12u; ++b) total_bucket_elems += bucket_vecs[b].size();
    out.buckets.reserve(std::max<size_t>(1u, total_bucket_elems));
    for (uint32_t b = 0u; b < 12u; ++b) {
        h.bucket_off[b] = static_cast<uint32_t>(out.buckets.size());
        h.bucket_len[b] = static_cast<uint32_t>(bucket_vecs[b].size());
        out.buckets.insert(out.buckets.end(), bucket_vecs[b].begin(), bucket_vecs[b].end());
    }
    if (out.buckets.empty()) {
        out.buckets.push_back(pc3_fast::FastEffect{});
    }

    // Cheap criteria bitsets (terrain, attempts, grace) & aux metadata.
    for (uint32_t i = 0u; i < 8u; ++i) {
        h.terrain_ok[i] = 0xFFFFFFFFu;
        h.attempts_ok[i] = 0xFFFFFFFFu;
    }
    const uint32_t g_off = plan.offset(Pc3CriteriaGroups);
    const uint32_t g_n = plan.count(Pc3CriteriaGroups);
    const uint32_t att_lo = plan.words[cfg_off + 10u];
    const uint32_t att_hi = plan.words[cfg_off + 11u];
    if (att_hi >= 256u) return Pc3Invalid;

    bool has_non_grace_cheap = false;
    bool has_cur_grace = false;
    bool has_mp_grace = false;
    bool has_aux = false;
    bool has_occ_enemy = false;
    uint32_t k7_groups[32] = {};
    uint32_t k7_count = 0u;
    bool k7_overflow = false;
    std::vector<uint32_t> primary_groups;
    std::vector<uint32_t> cur_grace_groups;
    std::vector<uint32_t> mp_grace_groups;

    for (uint32_t gi = 0u; gi < g_n; ++gi) {
        const uint32_t kind = plan.words[g_off + 4u * gi];
        const uint32_t scope = plan.words[g_off + 4u * gi + 1u];
        if (kind == 1u) {
            if (scope == 0u) {
                has_cur_grace = true;
                cur_grace_groups.push_back(gi);
            } else if (scope == 1u) {
                has_mp_grace = true;
                mp_grace_groups.push_back(gi);
            }
        } else if (kind == 2u) {
            primary_groups.push_back(gi);
        } else if (kind == 4u) {
            has_non_grace_cheap = true;
            for (uint32_t t = 0u; t < terr_n; ++t) {
                const uint32_t k0 = plan.words[terr_off + 6u * t + 4u];
                const uint32_t k1 = plan.words[terr_off + 6u * t + 5u];
                const bool ok = (k0 != 0u && pc3_host_group_contains(plan, gi, k0)) ||
                                (k1 != 0u && pc3_host_group_contains(plan, gi, k1));
                if (!ok) h.terrain_ok[t >> 5] &= ~(1u << (t & 31u));
            }
        } else if (kind == 5u) {
            has_non_grace_cheap = true;
            for (uint32_t t = 0u; t < terr_n; ++t) {
                if (!pc3_host_group_contains(plan, gi, t)) {
                    h.terrain_ok[t >> 5] &= ~(1u << (t & 31u));
                }
            }
        } else if (kind == 8u) {
            has_non_grace_cheap = true;
            for (uint32_t a = att_lo; a <= att_hi; ++a) {
                if (!pc3_host_group_contains(plan, gi, a)) {
                    h.attempts_ok[a >> 5] &= ~(1u << (a & 31u));
                }
            }
        } else if (kind == 6u) {
            has_aux = true;
        } else if (kind == 7u) {
            has_aux = true;
            if (k7_count < 32u) k7_groups[k7_count++] = gi;
            else k7_overflow = true;
        } else if (kind == 10u) {
            has_aux = true;
            has_occ_enemy = true;
        }
    }

    if (has_non_grace_cheap) h.flags |= 1u;
    if (has_cur_grace) h.flags |= 2u;
    if (has_mp_grace) h.flags |= 4u;
    if (has_aux) h.flags |= 8u;

    const bool has_grace = (plan_flags & 1u) != 0u;
    const bool has_mp_upgrade = (plan_flags & PC3_PLAN_FLAG_MASTERPIECE_UPGRADE) != 0u;
    if (has_cur_grace) {
        out.cur_grace_ok.assign(2048u, 0u);
        if (has_grace) {
            const uint32_t grace_off = plan.offset(Pc3Grace);
            for (uint32_t d = 0u; d < 65536u; ++d) {
                const uint32_t raw = plan.words[grace_off + d];
                const uint32_t gid = has_mp_upgrade ? (raw & 0xFFFFu) : raw;
                bool ok = true;
                for (uint32_t gi : cur_grace_groups) {
                    if (!pc3_host_group_contains(plan, gi, gid)) { ok = false; break; }
                }
                if (ok) out.cur_grace_ok[d >> 5] |= (1u << (d & 31u));
            }
        }
    }
    if (has_mp_grace) {
        out.mp_grace_ok.assign(2048u, 0u);
        if (has_mp_upgrade) {
            const uint32_t grace_off = plan.offset(Pc3Grace);
            for (uint32_t d = 0u; d < 65536u; ++d) {
                const uint32_t raw = plan.words[grace_off + d];
                const uint32_t gid = has_grace ? (raw >> 16) : raw;
                bool ok = true;
                for (uint32_t gi : mp_grace_groups) {
                    if (!pc3_host_group_contains(plan, gi, gid)) { ok = false; break; }
                }
                if (ok) out.mp_grace_ok[d >> 5] |= (1u << (d & 31u));
            }
        }
    }
    const bool has_prim_lut = (plan.count(Pc3PrimaryLookups) == 131072u) && !primary_groups.empty();
    if (((plan_flags & PC3_PLAN_FLAG_R4_PRIMARY_PIVOT) != 0u) || has_prim_lut) {
        if (has_prim_lut) h.flags |= 32u;
        out.r4_primary_ok.assign(4096u, 0u);
        const uint32_t prim_off = plan.offset(Pc3PrimaryLookups);
        for (uint32_t bonus = 0u; bonus < 2u; ++bonus) {
            for (uint32_t d = 0u; d < 65536u; ++d) {
                const uint32_t id = plan.words[prim_off + bonus * 65536u + d];
                bool ok = true;
                for (uint32_t gi : primary_groups) {
                    if (!pc3_host_group_contains(plan, gi, id)) { ok = false; break; }
                }
                if (ok) out.r4_primary_ok[bonus * 2048u + (d >> 5)] |= (1u << (d & 31u));
            }
        }
    }
    if (has_aux && !has_occ_enemy && !k7_overflow) {
        h.flags |= 16u;
        if (k7_count != 0u) {
            h.enemy_target_mask = (k7_count == 32u) ? 0xFFFFFFFFu : ((1u << k7_count) - 1u);
            const uint32_t enemy_off = plan.offset(Pc3Enemies);
            const uint32_t enemy_n = plan.count(Pc3Enemies);
            out.enemy_grp_mask.assign(enemy_n, 0u);
            for (uint32_t e = 0u; e < enemy_n; ++e) {
                const uint32_t key = plan.words[enemy_off + 8u * e];
                uint32_t mask = 0u;
                for (uint32_t b = 0u; b < k7_count; ++b) {
                    if (pc3_host_group_contains(plan, k7_groups[b], key)) mask |= (1u << b);
                }
                out.enemy_grp_mask[e] = mask;
            }
        }
    }
    return Pc3Ok;
}

struct Pc3PlanCacheSlot {
    Pc3DevBuf<uint> dev_words;
    Pc3DevBuf<pc3_fast::AccelHeader> dev_accel;
    Pc3DevBuf<uint16_t> dev_id_to_row;
    Pc3DevBuf<pc3_fast::FastEffect> dev_buckets;
    Pc3DevBuf<uint32_t> dev_r4_primary_ok;
    Pc3DevBuf<uint32_t> dev_cur_grace_ok;
    Pc3DevBuf<uint32_t> dev_mp_grace_ok;
    Pc3DevBuf<uint32_t> dev_enemy_grp_mask;
    std::vector<uint> shadow;
    uint64_t digest_lo = 0;
    uint64_t digest_hi = 0;
    uint64_t family_end = 0;
    uint32_t accel_flags = 0;
    uint64_t last_used = 0;
    void invalidate_meta() noexcept {
        shadow.clear();
        digest_lo = 0;
        digest_hi = 0;
        family_end = 0;
        accel_flags = 0;
        last_used = 0;
    }
    void reset() noexcept {
        dev_words.reset();
        dev_accel.reset();
        dev_id_to_row.reset();
        dev_buckets.reset();
        dev_r4_primary_ok.reset();
        dev_cur_grace_ok.reset();
        dev_mp_grace_ok.reset();
        dev_enemy_grp_mask.reset();
        invalidate_meta();
    }
};

struct Pc3CudaContext {
    static constexpr size_t kPlanCacheSlots = 4;
    cudaStream_t stream = nullptr;
    Pc3PlanCacheSlot plans[kPlanCacheSlots];
    uint64_t use_clock = 0;
    Pc3DevBuf<uint> dev_seeds;
    Pc3DevBuf<P3Record> dev_records;
    Pc3DevBuf<uint> dev_aux_indices;
    Pc3DevBuf<uint> dev_compact;
    Pc3DevBuf<uint> dev_totals;
    Pc3DevBuf<uint> dev_results;
    Pc3DevBuf<uint> dev_probe;
    Pc3PinnedBuf<uint> pinned_stats;
    Pc3PinnedBuf<uint> pinned_output;
    Pc3PinnedBuf<uint> pinned_plan;
    Pc3PinnedBuf<uint> pinned_seeds;
    Pc3PinnedBuf<uint> pinned_probe;

    // Never invoke CUDA runtime APIs from destructors (CRT teardown / loader lock safety).
    // Cleanup happens exclusively via explicit destroy() calls during runtime eviction/error handling.
    ~Pc3CudaContext() = default;

    void drain() noexcept {
        if (stream) {
            (void)cudaStreamSynchronize(stream);
        }
    }

    void destroy() noexcept {
        drain();
        for (auto& slot : plans) slot.reset();
        dev_seeds.reset();
        dev_records.reset();
        dev_aux_indices.reset();
        dev_compact.reset();
        dev_totals.reset();
        dev_results.reset();
        dev_probe.reset();
        pinned_stats.reset();
        pinned_output.reset();
        pinned_plan.reset();
        pinned_seeds.reset();
        pinned_probe.reset();
        if (stream) {
            (void)cudaStreamDestroy(stream);
            stream = nullptr;
        }
        use_clock = 0;
    }

    cudaError_t ensure_stream() noexcept {
        if (stream) return cudaSuccess;
        return cudaStreamCreateWithFlags(&stream, cudaStreamNonBlocking);
    }

    uint32_t get_or_upload_plan(const pc3::Plan& plan, bool filtering,
                                uint64_t start, uint64_t stop,
                                const uint** out_dev_ptr,
                                const pc3_fast::AccelHeader** out_accel_ptr,
                                uint32_t& out_accel_flags,
                                cudaError_t& out_cuda_err) {
        out_cuda_err = cudaSuccess;
        if (!plan.words || plan.size < pc3::header_words) return Pc3Invalid;
        const size_t bytes = size_t(plan.size) * sizeof(uint);
        uint64_t dlo = 0, dhi = 0;
        pc3_plan_digest(plan.words, plan.size, dlo, dhi);
        for (auto& slot : plans) {
            if (slot.dev_words.ptr &&
                slot.shadow.size() == plan.size &&
                slot.digest_lo == dlo &&
                slot.digest_hi == dhi &&
                std::memcmp(slot.shadow.data(), plan.words, bytes) == 0) {
                const uint32_t bounds = pc3::validate_window_bounds(slot.family_end, filtering, start, stop);
                if (bounds != Pc3Ok) return bounds;
                slot.last_used = ++use_clock;
                *out_dev_ptr = slot.dev_words.ptr;
                *out_accel_ptr = slot.dev_accel.ptr;
                out_accel_flags = slot.accel_flags;
                return Pc3Ok;
            }
        }

        // Cache miss: validate the full plan once and build acceleration tables on CPU.
        const uint32_t val = pc3::validate(plan, filtering, start, stop);
        if (val != Pc3Ok) return val;
        Pc3HostAccel accel;
        const uint32_t build_status = pc3_build_host_accel(plan, accel);
        if (build_status != Pc3Ok) return build_status;

        size_t victim = 0;
        for (size_t i = 1; i < kPlanCacheSlots; ++i) {
            if (!plans[i].dev_words.ptr) { victim = i; break; }
            if (plans[i].last_used < plans[victim].last_used) victim = i;
        }

        // Allocate the new shadow BEFORE touching the victim or starting any DMA so OOM
        // leaves the victim slot and device buffers completely intact.
        std::vector<uint> new_shadow;
        new_shadow.assign(plan.words, plan.words + plan.size);

        auto& slot = plans[victim];
        slot.invalidate_meta();

        auto upload_vec = [&](auto& dev_buf, const auto& vec, size_t align) -> cudaError_t {
            if (vec.empty()) return cudaSuccess;
            cudaError_t e = dev_buf.ensure(vec.size(), align);
            if (e != cudaSuccess) return e;
            return cudaMemcpyAsync(dev_buf.ptr, vec.data(), vec.size() * sizeof(vec[0]),
                                   cudaMemcpyHostToDevice, stream);
        };

        cudaError_t err = slot.dev_words.ensure(plan.size, 4096u);
        if (err == cudaSuccess) err = pinned_plan.ensure(plan.size, 4096u);
        if (err == cudaSuccess) {
            std::memcpy(pinned_plan.ptr, plan.words, bytes);
            err = cudaMemcpyAsync(slot.dev_words.ptr, pinned_plan.ptr, bytes,
                                  cudaMemcpyHostToDevice, stream);
        }
        if (err == cudaSuccess) err = upload_vec(slot.dev_id_to_row, accel.id_to_row, 1024u);
        if (err == cudaSuccess) err = upload_vec(slot.dev_buckets, accel.buckets, 256u);
        if (err == cudaSuccess) err = upload_vec(slot.dev_r4_primary_ok, accel.r4_primary_ok, 256u);
        if (err == cudaSuccess) err = upload_vec(slot.dev_cur_grace_ok, accel.cur_grace_ok, 256u);
        if (err == cudaSuccess) err = upload_vec(slot.dev_mp_grace_ok, accel.mp_grace_ok, 256u);
        if (err == cudaSuccess) err = upload_vec(slot.dev_enemy_grp_mask, accel.enemy_grp_mask, 256u);
        if (err == cudaSuccess) err = slot.dev_accel.ensure(1u);
        if (err == cudaSuccess) {
            accel.header.id_to_row = slot.dev_id_to_row.ptr;
            accel.header.buckets = slot.dev_buckets.ptr;
            accel.header.r4_primary_ok = accel.r4_primary_ok.empty() ? nullptr : slot.dev_r4_primary_ok.ptr;
            accel.header.cur_grace_ok = accel.cur_grace_ok.empty() ? nullptr : slot.dev_cur_grace_ok.ptr;
            accel.header.mp_grace_ok = accel.mp_grace_ok.empty() ? nullptr : slot.dev_mp_grace_ok.ptr;
            accel.header.enemy_grp_mask = accel.enemy_grp_mask.empty() ? nullptr : slot.dev_enemy_grp_mask.ptr;
            err = cudaMemcpyAsync(slot.dev_accel.ptr, &accel.header, sizeof(accel.header),
                                  cudaMemcpyHostToDevice, stream);
        }
        // Synchronize host-stack/vector copies on cache miss before returning so local vectors remain valid.
        if (err == cudaSuccess) err = cudaStreamSynchronize(stream);
        if (err != cudaSuccess) {
            out_cuda_err = err;
            return Pc3DeviceFailure;
        }

        slot.shadow.swap(new_shadow);
        slot.digest_lo = dlo;
        slot.digest_hi = dhi;
        slot.family_end = pc3::compute_family_end(plan);
        slot.accel_flags = accel.header.flags;
        slot.last_used = ++use_clock;
        *out_dev_ptr = slot.dev_words.ptr;
        *out_accel_ptr = slot.dev_accel.ptr;
        out_accel_flags = slot.accel_flags;
        return Pc3Ok;
    }
};

struct Pc3PoisonEntry {
    int device_id = -1;
    uint32_t stage = Pc3NoStage;
    cudaError_t code = cudaSuccess;
};

struct Pc3GlobalState {
    static constexpr size_t kMaxPoisonEntries = 64;
    std::mutex mutex;
    std::map<int, std::unique_ptr<Pc3CudaContext>> contexts;
    Pc3PoisonEntry poisoned[kMaxPoisonEntries] = {};
    size_t poisoned_count = 0;
    bool poison_overflow = false;
    uint32_t overflow_stage = Pc3NoStage;
    cudaError_t overflow_code = cudaSuccess;

    bool is_poisoned(int device_id, uint32_t& out_stage, cudaError_t& out_code) const noexcept {
        for (size_t i = 0; i < poisoned_count; ++i) {
            if (poisoned[i].device_id == device_id) {
                out_stage = poisoned[i].stage;
                out_code = poisoned[i].code;
                return true;
            }
        }
        if (poison_overflow) {
            out_stage = overflow_stage;
            out_code = overflow_code;
            return true;
        }
        return false;
    }

    void record_poison(int device_id, uint32_t stage, cudaError_t code) noexcept {
        for (size_t i = 0; i < poisoned_count; ++i) {
            if (poisoned[i].device_id == device_id) return; // Preserve first error code.
        }
        if (poisoned_count < kMaxPoisonEntries) {
            poisoned[poisoned_count++] = {device_id, stage, code};
        } else if (!poison_overflow) {
            poison_overflow = true;
            overflow_stage = stage;
            overflow_code = code;
        }
    }
};

// Intentionally immortal heap singleton: never destroyed at DLL unload or CRT exit,
// eliminating post-main CUDA runtime calls and loader-lock teardown hazards.
// Catch outside the local static initialization so a transient allocation failure
// does not permanently cache nullptr and subsequent calls retry cleanly.
Pc3GlobalState* pc3_global_state() noexcept {
    try {
        static Pc3GlobalState* const state = new Pc3GlobalState();
        return state;
    } catch (...) {
        return nullptr;
    }
}

void pc3_reset_context(Pc3GlobalState& state, int device_id, bool clear_last_error) noexcept {
    auto it = state.contexts.find(device_id);
    if (it != state.contexts.end()) {
        int prev_device = 0;
        const bool have_prev = (cudaGetDevice(&prev_device) == cudaSuccess);
        const bool switched = (have_prev && prev_device != device_id &&
                               cudaSetDevice(device_id) == cudaSuccess);
        if (!have_prev || prev_device == device_id || switched) {
            if (it->second) it->second->destroy();
        }
        if (switched) {
            (void)cudaSetDevice(prev_device);
        }
        state.contexts.erase(it);
    }
    if (clear_last_error) {
        (void)cudaGetLastError();
    }
}

void pc3_handle_context_failure(Pc3GlobalState& state, int device_id,
                                uint32_t stage, cudaError_t code) noexcept {
    const bool fatal = pc3_is_fatal_context_error(code);
    if (fatal) {
        state.record_poison(device_id, stage, code);
    }
    pc3_reset_context(state, device_id, !fatal);
}

Pc3CudaContext* pc3_get_context(Pc3GlobalState& state, int& out_device, bool& out_have_device,
                                uint32_t& out_stage, cudaError_t& out_err) {
    out_device = 0;
    out_have_device = false;
    out_err = cudaGetDevice(&out_device);
    if (out_err != cudaSuccess) return nullptr;
    out_have_device = true;

    if (state.is_poisoned(out_device, out_stage, out_err)) {
        return nullptr;
    }

    auto it = state.contexts.find(out_device);
    if (it == state.contexts.end()) {
        std::unique_ptr<Pc3CudaContext> fresh(new (std::nothrow) Pc3CudaContext());
        if (!fresh) {
            out_err = cudaErrorMemoryAllocation;
            return nullptr;
        }
        // std::map::emplace may throw std::bad_alloc; callers catch inside the lock.
        it = state.contexts.emplace(out_device, std::move(fresh)).first;
    }
    out_err = it->second->ensure_stream();
    if (out_err != cudaSuccess) {
        pc3_handle_context_failure(state, out_device, out_stage, out_err);
        return nullptr;
    }
    return it->second.get();
}

uint pc3_run_cuda(const pc3::Plan& plan, bool filtering, uint64_t start, uint64_t stop,
                  uint capacity, const uint* seeds, void* output, Pc3PageInfo& info) noexcept {
    uint stats[pc3::counters] = {};

    Pc3GlobalState* state = pc3_global_state();
    if (!state) {
        info.native_stage = Pc3Upload;
        info.native_code = static_cast<uint>(cudaErrorMemoryAllocation);
        return Pc3DeviceFailure;
    }

    try {
        std::lock_guard<std::mutex> lock(state->mutex);
        int device_id = 0;
        bool have_device = false;
        try {
            cudaError_t init_err = cudaSuccess;
            info.native_stage = Pc3Upload;
            Pc3CudaContext* ctx =
                pc3_get_context(*state, device_id, have_device, info.native_stage, init_err);
            if (!ctx) {
                info.native_code = static_cast<uint>(init_err);
                return Pc3DeviceFailure;
            }
            auto fail = [&](cudaError_t code) noexcept -> uint {
                info.native_code = static_cast<uint>(code);
                pc3_handle_context_failure(*state, device_id, info.native_stage, code);
                return Pc3DeviceFailure;
            };
            auto check = [&](cudaError_t code) noexcept -> bool {
                if (code == cudaSuccess) return true;
                info.native_code = static_cast<uint>(code);
                return false;
            };

            const uint* dev_plan = nullptr;
            const pc3_fast::AccelHeader* dev_accel = nullptr;
            uint32_t accel_flags = 0u;
            cudaError_t plan_cuda_err = cudaSuccess;
            const uint32_t plan_status = ctx->get_or_upload_plan(
                plan, filtering, start, stop, &dev_plan, &dev_accel, accel_flags, plan_cuda_err);
            if (plan_status != Pc3Ok) {
                if (plan_status == Pc3DeviceFailure) return fail(plan_cuda_err);
                info.native_stage = Pc3NoStage;
                return plan_status;
            }
            if (start == stop) return pc3::complete(info, start, stop, capacity, stats);

            const auto count = static_cast<uint>(stop - start);
            const uint output_words = filtering ? count : std::max(1u, capacity * 2u);
            const uint record_cap = std::min(count, pc3::dispatch_limit);

            if (!check(ctx->dev_results.ensure(output_words, 4096u)) ||
                !check(ctx->dev_totals.ensure(pc3::counters)) ||
                !check(ctx->dev_compact.ensure(2u)) ||
                !check(ctx->dev_records.ensure(record_cap, 1024u)) ||
                !check(ctx->dev_aux_indices.ensure(record_cap, 1024u)) ||
                !check(ctx->pinned_stats.ensure(pc3::counters)) ||
                !check(cudaMemsetAsync(ctx->dev_totals.ptr, 0, sizeof(stats), ctx->stream))) {
                return fail(static_cast<cudaError_t>(info.native_code));
            }

            if (filtering) {
                const size_t seed_bytes = size_t(count) * sizeof(uint);
                if (!check(ctx->dev_seeds.ensure(count, 4096u)) ||
                    !check(ctx->pinned_seeds.ensure(count, 4096u))) {
                    return fail(static_cast<cudaError_t>(info.native_code));
                }
                std::memcpy(ctx->pinned_seeds.ptr, seeds, seed_bytes);
                if (!check(cudaMemcpyAsync(ctx->dev_seeds.ptr, ctx->pinned_seeds.ptr, seed_bytes,
                                           cudaMemcpyHostToDevice, ctx->stream)) ||
                    !check(cudaMemsetAsync(ctx->dev_results.ptr, 0, size_t(output_words) * sizeof(uint),
                                           ctx->stream))) {
                    return fail(static_cast<cudaError_t>(info.native_code));
                }
            }

            const bool total_aux = (plan.words[13] & PC3_PLAN_FLAG_TOTAL_AUXILIARY) != 0u;
            const bool run_aux_stage = !total_aux || ((accel_flags & 8u) != 0u);
            const bool wide_blocks = (plan.count(Pc3BlockedKeys) > 64u);
            constexpr uint kEnumThreads = 256u;
            constexpr uint kEvalThreads = 64u;
            constexpr uint kFinishThreads = 128u;

            info.native_stage = Pc3Dispatch;
            for (uint64_t first = start; first < stop; ) {
                const auto d = pc3::dispatch(plan, first, stop, start, capacity, filtering);
                const uint enum_grid = (d.count + kEnumThreads - 1u) / kEnumThreads;
                const uint eval_grid = std::min((d.count + kEvalThreads - 1u) / kEvalThreads, 1024u);
                const uint fin_grid = std::min((d.count + kFinishThreads - 1u) / kFinishThreads, 512u);
                if (!check(cudaMemsetAsync(ctx->dev_compact.ptr, 0, 2u * sizeof(uint), ctx->stream))) {
                    return fail(static_cast<cudaError_t>(info.native_code));
                }
                pc3_cuda_enumerate<<<enum_grid, kEnumThreads, 0, ctx->stream>>>(
                    dev_plan, dev_accel, d, ctx->dev_seeds.ptr, ctx->dev_records.ptr, ctx->dev_compact.ptr);
                if (!check(cudaGetLastError())) return fail(static_cast<cudaError_t>(info.native_code));
                pc3_cuda_effects<<<eval_grid, kEvalThreads, 0, ctx->stream>>>(
                    dev_plan, dev_accel, ctx->dev_records.ptr, ctx->dev_compact.ptr,
                    ctx->dev_aux_indices.ptr, filtering, total_aux, run_aux_stage);
                if (!check(cudaGetLastError())) return fail(static_cast<cudaError_t>(info.native_code));
                if (run_aux_stage) {
                    if (wide_blocks) {
                        pc3_cuda_auxiliary<true><<<eval_grid, kEvalThreads, 0, ctx->stream>>>(
                            dev_plan, dev_accel, ctx->dev_records.ptr, ctx->dev_compact.ptr, ctx->dev_aux_indices.ptr);
                    } else {
                        pc3_cuda_auxiliary<false><<<eval_grid, kEvalThreads, 0, ctx->stream>>>(
                            dev_plan, dev_accel, ctx->dev_records.ptr, ctx->dev_compact.ptr, ctx->dev_aux_indices.ptr);
                    }
                    if (!check(cudaGetLastError())) return fail(static_cast<cudaError_t>(info.native_code));
                }
                pc3_cuda_finish<<<fin_grid, kFinishThreads, 0, ctx->stream>>>(
                    d, ctx->dev_records.ptr, ctx->dev_compact.ptr, ctx->dev_totals.ptr, ctx->dev_results.ptr);
                if (!check(cudaGetLastError())) return fail(static_cast<cudaError_t>(info.native_code));
                first += d.count;
            }
            // Queue tiny stats copy before a single sync so 0-hit windows pay only 1 host-GPU sync.
            if (!check(cudaMemcpyAsync(ctx->pinned_stats.ptr, ctx->dev_totals.ptr, sizeof(stats),
                                       cudaMemcpyDeviceToHost, ctx->stream)) ||
                !check(cudaStreamSynchronize(ctx->stream))) {
                return fail(static_cast<cudaError_t>(info.native_code));
            }
            info.native_stage = Pc3Readback;
            std::memcpy(stats, ctx->pinned_stats.ptr, sizeof(stats));
            if (!stats[6] && stats[0] <= capacity) {
                const size_t result_words = filtering ? size_t(count) : size_t(2u) * stats[0];
                if (result_words) {
                    const size_t result_bytes = result_words * sizeof(uint);
                    if (!check(ctx->pinned_output.ensure(result_words, 4096u)) ||
                        !check(cudaMemcpyAsync(ctx->pinned_output.ptr, ctx->dev_results.ptr, result_bytes,
                                               cudaMemcpyDeviceToHost, ctx->stream)) ||
                        !check(cudaStreamSynchronize(ctx->stream))) {
                        return fail(static_cast<cudaError_t>(info.native_code));
                    }
                    std::memcpy(output, ctx->pinned_output.ptr, result_bytes);
                }
            }
            return pc3::complete(info, start, stop, capacity, stats);
        } catch (const std::bad_alloc&) {
            if (have_device) {
                pc3_reset_context(*state, device_id, true);
            } else {
                (void)cudaGetLastError();
            }
            info.native_code = static_cast<uint>(cudaErrorMemoryAllocation);
            return Pc3DeviceFailure;
        } catch (...) {
            if (have_device) {
                pc3_reset_context(*state, device_id, true);
            } else {
                (void)cudaGetLastError();
            }
            info.native_code = static_cast<uint>(cudaErrorUnknown);
            return Pc3DeviceFailure;
        }
    } catch (...) {
        info.native_code = static_cast<uint>(cudaErrorUnknown);
        return Pc3DeviceFailure;
    }
}
} // namespace

extern "C" __declspec(dllexport) uint32_t pc3_seed_search_abi_version() {
    return PC3_SEED_SEARCH_ABI;
}
extern "C" __declspec(dllexport) uint32_t pc3_seed_search_probe(uint32_t, Pc3Caps* caps) {
    if (!caps || caps->struct_bytes != sizeof(Pc3Caps)) return Pc3Invalid;
    try {
        *caps = {};
        caps->struct_bytes = sizeof(Pc3Caps);
        Pc3GlobalState* state = pc3_global_state();
        if (!state) return Pc3DeviceFailure;
        std::lock_guard<std::mutex> lock(state->mutex);
        int device_id = 0;
        bool have_device = false;
        try {
            uint32_t stage = Pc3Upload;
            cudaError_t err = cudaSuccess;
            Pc3CudaContext* ctx = pc3_get_context(*state, device_id, have_device, stage, err);
            if (!ctx) return Pc3DeviceFailure;
            err = ctx->dev_probe.ensure(4u);
            if (err == cudaSuccess) err = ctx->pinned_probe.ensure(4u);
            if (err != cudaSuccess) {
                pc3_handle_context_failure(*state, device_id, Pc3Upload, err);
                return Pc3DeviceFailure;
            }
            pc3_cuda_self_test<<<1, 4, 0, ctx->stream>>>(ctx->dev_probe.ptr);
            err = cudaGetLastError();
            if (err == cudaSuccess) err = cudaStreamSynchronize(ctx->stream);
            if (err != cudaSuccess) {
                pc3_handle_context_failure(*state, device_id, Pc3Dispatch, err);
                return Pc3DeviceFailure;
            }
            err = cudaMemcpyAsync(ctx->pinned_probe.ptr, ctx->dev_probe.ptr, 4u * sizeof(uint),
                                  cudaMemcpyDeviceToHost, ctx->stream);
            if (err == cudaSuccess) err = cudaStreamSynchronize(ctx->stream);
            if (err != cudaSuccess) {
                pc3_handle_context_failure(*state, device_id, Pc3Readback, err);
                return Pc3DeviceFailure;
            }
            if (!pc3::probe_answers(ctx->pinned_probe.ptr)) return Pc3EvaluationFault;
            pc3::caps(*caps, 1);
            return Pc3Ok;
        } catch (...) {
            if (have_device) {
                pc3_reset_context(*state, device_id, true);
            } else {
                (void)cudaGetLastError();
            }
            return Pc3DeviceFailure;
        }
    } catch (...) {
        return Pc3DeviceFailure;
    }
}
extern "C" __declspec(dllexport) uint32_t pc3_seed_search_collect(
    const uint32_t* words, uint32_t size, const Pc3Window* w, Pc3Hit* hits, Pc3PageInfo* info) {
    try {
        if (!pc3::begin(info, 1) || !pc3::window(w, hits)) return Pc3Invalid;
        const pc3::Plan plan{words, size};
        return pc3_run_cuda(plan, false, w->start_flat, w->stop_flat, w->output_capacity, nullptr, hits, *info);
    } catch (...) {
        if (info && info->struct_bytes == sizeof(Pc3PageInfo)) {
            info->native_code = static_cast<uint>(cudaErrorUnknown);
        }
        return Pc3DeviceFailure;
    }
}
extern "C" __declspec(dllexport) uint32_t pc3_seed_search_filter(
    const uint32_t* words, uint32_t size, uint32_t, const uint32_t* seeds, uint32_t count,
    uint32_t* outcomes, Pc3PageInfo* info) {
    try {
        if (!pc3::begin(info, 1) || (count && (!seeds || !outcomes))) return Pc3Invalid;
        const pc3::Plan plan{words, size};
        return pc3_run_cuda(plan, true, 0, count, count, seeds, outcomes, *info);
    } catch (...) {
        if (info && info->struct_bytes == sizeof(Pc3PageInfo)) {
            info->native_code = static_cast<uint>(cudaErrorUnknown);
        }
        return Pc3DeviceFailure;
    }
}
