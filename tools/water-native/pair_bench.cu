// Compare implementations of the same regularized pair-kernel system:
//   cpu_dense, cpu_compact, cpu_pcg (spectral Woodbury PCG),
//   cuda_dense, cuda_compact (heavy/light balanced gather),
//   cuda_pcg (GPU heavy/light Woodbury PCG),
//   cuda_mixed (GPU FP32 cuSOLVER Cholesky + FP64 Compact iterative refinement).
// The held-out labels are deliberately zero in the sole input file.
// Standalone audit, not a Studio dependency.
#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstdint>
#include <fstream>
#include <iomanip>
#include <iostream>
#include <numeric>
#include <set>
#include <sstream>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>
#include <immintrin.h>
#include <cublas_v2.h>
#include <cuda_runtime.h>
#include <cusolverDn.h>

#ifdef _MSC_VER
#pragma comment(lib, "cusolver.lib")
#endif

namespace {
constexpr int D = 13, width = 256, group_size = 16, max_steps = 4000;
constexpr int PRECOND_R = 400, pcg_group_size = 8;
constexpr double ridge = 0.01, tolerance = 1.e-10;
constexpr double unit = 1. / ((D - 1) * (1. + 1.5 * D));
using Vec = std::vector<double>;
using Key = std::array<int, D>;
using Clock = std::chrono::steady_clock;
struct Data { std::vector<Key> train, test; Vec b; double mean; };

double elapsed(Clock::time_point t) {
    return std::chrono::duration<double, std::milli>(Clock::now() - t).count();
}
void ensure(bool ok, const std::string& msg) {
    if (!ok) throw std::runtime_error(msg);
}
void cu(cudaError_t status) {
    if (status != cudaSuccess) throw std::runtime_error(cudaGetErrorString(status));
}
void blas(cublasStatus_t status) {
    ensure(status == CUBLAS_STATUS_SUCCESS, "cuBLAS error " + std::to_string(int(status)));
}
void solver_check(cusolverStatus_t status) {
    ensure(status == CUSOLVER_STATUS_SUCCESS, "cuSOLVER error " + std::to_string(int(status)));
}

Data load(const char* path) {
    std::ifstream f(path);
    ensure(bool(f), "CSV not found");
    std::string s;
    Data data{};
    std::set<Key> seen;
    while (std::getline(f, s)) {
        std::replace(s.begin(), s.end(), ',', ' ');
        std::istringstream input(s);
        int fold = -1, label = -1;
        input >> fold;
        ensure(fold >= 0 && fold <= 4, "fold");
        Key key{};
        for (auto& c : key) ensure(bool(input >> c) && c >= 0 && c < 65536, "feature");
        ensure(bool(input >> label) && label >= 0, "label");
        ensure((input >> std::ws).eof(), "unexpected CSV fields");
        ensure(seen.insert(key).second, "duplicate feature vector");
        if (fold == 4) {
            ensure(label == 0, "held-out labels must be masked");
            data.test.push_back(key);
        } else {
            ensure(label > 0, "training labels");
            data.train.push_back(key);
            data.b.push_back(label);
        }
    }
    ensure(data.train.size() == 3092 && data.test.size() == 1349, "unexpected roster");
    data.mean = std::accumulate(data.b.begin(), data.b.end(), 0.) / data.b.size();
    for (auto& e : data.b) e -= data.mean;
    return data;
}

double kernel(const Key& a, const Key& b) {
    int m = 0;
    for (int j = 0; j < D; ++j) m += a[j] == b[j];
    return (1. + m + 0.5 * m * (m - 1) / (D - 1)) / (1. + 1.5 * D);
}

double dot(const Vec& x, const Vec& y) {
    return std::inner_product(x.begin(), x.end(), y.begin(), 0.);
}

struct Dense {
    int n;
    Vec a;
    explicit Dense(const std::vector<Key>& k) : n(int(k.size())), a(size_t(n) * n) {
        for (int i = 0; i < n; ++i)
            for (int j = 0; j <= i; ++j)
                a[i * n + j] = a[j * n + i] = kernel(k[i], k[j]) + (i == j ? ridge : 0.);
    }
    void operator()(const Vec& x, Vec& y) const {
        for (int i = 0; i < n; ++i) {
            const double* row = a.data() + i * n;
            __m256d lo = _mm256_setzero_pd(), hi = lo;
            int j = 0;
            for (; j + 7 < n; j += 8) {
                lo = _mm256_add_pd(lo, _mm256_mul_pd(_mm256_loadu_pd(row + j), _mm256_loadu_pd(x.data() + j)));
                hi = _mm256_add_pd(hi, _mm256_mul_pd(_mm256_loadu_pd(row + j + 4), _mm256_loadu_pd(x.data() + j + 4)));
            }
            double acc[4];
            _mm256_storeu_pd(acc, _mm256_add_pd(lo, hi));
            double s = (acc[0] + acc[2]) + (acc[1] + acc[3]);
            for (; j < n; ++j) s += row[j] * x[j];
            y[i] = s;
        }
    }
};

struct FlatMap {
    struct Slot { uint64_t key; double val; bool used; };
    std::vector<Slot> tab;
    size_t mask, occupied = 0;
    explicit FlatMap(size_t pow2) : tab(pow2, {0, 0., false}), mask(pow2 - 1) {
        ensure(pow2 >= 2 && (pow2 & mask) == 0, "invalid table size");
    }
    static size_t mix(uint64_t k) {
        k ^= k >> 33; k *= 0xff51afd7ed558ccdULL;
        k ^= k >> 33; k *= 0xc4ceb9fe1a85ec53ULL;
        return size_t(k ^ (k >> 33));
    }
    void add(uint64_t key, double delta) {
        // Preserve an empty slot for every unsuccessful lookup. The frozen
        // roster does not bound the number of distinct categorical features.
        if (occupied >= tab.size() - tab.size() / 4 - 1) {
            FlatMap expanded(tab.size() * 2);
            for (const auto& s : tab) if (s.used) expanded.add(s.key, s.val);
            *this = std::move(expanded);
        }
        size_t i = mix(key) & mask;
        while (tab[i].used && tab[i].key != key) i = (i + 1) & mask;
        if (!tab[i].used) { tab[i] = {key, delta, true}; ++occupied; }
        else { tab[i].val += delta; }
    }
    double find(uint64_t key) const {
        size_t i = mix(key) & mask;
        while (tab[i].used) {
            if (tab[i].key == key) return tab[i].val;
            i = (i + 1) & mask;
        }
        return 0.;
    }
};

// Sort-based compact indicator factorization sorted by descending spectral norm
// `coeff * degree` so the leading prefix [0..r) forms the Woodbury preconditioner.
struct Compact {
    int n, original = 0, r = 0;
    Vec diag, coeff;
    std::vector<int> starts{0}, indices, rows{0}, columns;
    // Heavy prefix [0..r) sparse transpose for GPU Woodbury preconditioner
    std::vector<int> heavy_rows{0}, heavy_columns;

    explicit Compact(const std::vector<Key>& k) : n(int(k.size())), diag(n, ridge) {
        struct Occ { uint64_t key; int row; };
        std::vector<Occ> occs;
        occs.reserve(size_t(n) * (1 + D + D * (D - 1) / 2));
        for (int i = 0; i < n; ++i) {
            occs.push_back({UINT64_MAX, i});
            for (int j = 0; j < D; ++j) {
                uint64_t sk = (1ULL << 60) | (uint64_t(j) << 16) | uint64_t(k[i][j]);
                occs.push_back({sk, i});
                for (int l = j + 1; l < D; ++l) {
                    uint64_t pk = (uint64_t(j) << 40) | (uint64_t(k[i][j]) << 24) |
                                  (uint64_t(l) << 16) | uint64_t(k[i][l]);
                    occs.push_back({pk, i});
                }
            }
        }
        std::sort(occs.begin(), occs.end(), [](const Occ& a, const Occ& b) {
            return a.key != b.key ? a.key < b.key : a.row < b.row;
        });

        struct SupSpan { uint64_t hash; int offset, len, weight; };
        std::vector<int> pool;
        pool.reserve(occs.size());
        std::vector<SupSpan> spans;
        spans.reserve(40000);
        for (size_t s = 0; s < occs.size(); ) {
            size_t e = s + 1;
            while (e < occs.size() && occs[e].key == occs[s].key) ++e;
            const int w = occs[s].key >= (1ULL << 60) ? (D - 1) : 1;
            const int len = int(e - s);
            if (len == 1) {
                diag[occs[s].row] += w * unit;
            } else {
                const int off = int(pool.size());
                uint64_t h = uint64_t(len) * 0x9e3779b97f4a7c15ULL;
                for (size_t t = s; t < e; ++t) {
                    int row = occs[t].row;
                    pool.push_back(row);
                    h ^= uint64_t(row) + 0x9e3779b97f4a7c15ULL + (h << 6) + (h >> 2);
                }
                spans.push_back({h, off, len, w});
            }
            ++original;
            s = e;
        }
        std::sort(spans.begin(), spans.end(), [&](const SupSpan& a, const SupSpan& b) {
            if (a.hash != b.hash) return a.hash < b.hash;
            if (a.len != b.len) return a.len < b.len;
            return std::lexicographical_compare(
                pool.begin() + a.offset, pool.begin() + a.offset + a.len,
                pool.begin() + b.offset, pool.begin() + b.offset + b.len);
        });
        struct Entry { int offset, len; double c; };
        std::vector<Entry> nonsing;
        nonsing.reserve(spans.size());
        for (size_t s = 0; s < spans.size(); ) {
            int wsum = spans[s].weight;
            size_t e = s + 1;
            while (e < spans.size() && spans[e].hash == spans[s].hash && spans[e].len == spans[s].len &&
                   std::equal(pool.begin() + spans[s].offset, pool.begin() + spans[s].offset + spans[s].len,
                              pool.begin() + spans[e].offset)) {
                wsum += spans[e].weight;
                ++e;
            }
            nonsing.push_back({spans[s].offset, spans[s].len, wsum * unit});
            s = e;
        }
        std::sort(nonsing.begin(), nonsing.end(), [](const Entry& a, const Entry& b) {
            return a.c * a.len > b.c * b.len;
        });
        std::vector<std::vector<int>> byrow(n), heavy_byrow(n);
        r = std::min(PRECOND_R, int(nonsing.size()));
        for (int f = 0; f < int(nonsing.size()); ++f) {
            const int off = nonsing[f].offset, len = nonsing[f].len;
            const double c = nonsing[f].c;
            for (int t = 0; t < len; ++t) {
                int i = pool[off + t];
                indices.push_back(i);
                byrow[i].push_back(f);
                if (f < r) heavy_byrow[i].push_back(f);
            }
            starts.push_back(int(indices.size()));
            coeff.push_back(c);
        }
        for (const auto& row : byrow) {
            columns.insert(columns.end(), row.begin(), row.end());
            rows.push_back(int(columns.size()));
        }
        for (const auto& row : heavy_byrow) {
            heavy_columns.insert(heavy_columns.end(), row.begin(), row.end());
            heavy_rows.push_back(int(heavy_columns.size()));
        }
    }

    void operator()(const Vec& x, Vec& y) const {
        for (int i = 0; i < n; ++i) y[i] = diag[i] * x[i];
        for (int j = 0; j < int(coeff.size()); ++j) {
            double a = 0.;
            for (int t = starts[j]; t < starts[j + 1]; ++t) a += x[indices[t]];
            a *= coeff[j];
            for (int t = starts[j]; t < starts[j + 1]; ++t) y[indices[t]] += a;
        }
    }
};

// Exact spectral-norm Woodbury preconditioner M = D + Phi_H W_H Phi_H^T.
struct WoodburyPrecond {
    int n, r;
    Vec inv_diag;
    Vec chol_col; // r x r column-major lower Cholesky L (ready for both CPU and cuBLAS dtrsv!)

    explicit WoodburyPrecond(const Compact& c)
        : n(c.n), r(c.r), inv_diag(n), chol_col(size_t(r) * r, 0.) {
        for (int i = 0; i < n; ++i) inv_diag[i] = 1. / c.diag[i];
        std::vector<std::vector<int>> row_heavy(n);
        for (int f = 0; f < r; ++f) {
            for (int t = c.starts[f]; t < c.starts[f + 1]; ++t) {
                row_heavy[c.indices[t]].push_back(f);
            }
        }
        Vec mat(size_t(r) * r, 0.);
        for (int f = 0; f < r; ++f) mat[size_t(f) * r + f] = 1. / c.coeff[f];
        for (int row = 0; row < n; ++row) {
            const double w = inv_diag[row];
            const auto& feats = row_heavy[row];
            for (size_t ia = 0; ia < feats.size(); ++ia) {
                const int a = feats[ia];
                double* row_a = mat.data() + size_t(a) * r;
                for (size_t ib = ia; ib < feats.size(); ++ib) row_a[feats[ib]] += w;
            }
        }
        // Lower-triangular Cholesky in row-major `mat`
        for (int i = 0; i < r; ++i)
            for (int j = 0; j < i; ++j) mat[size_t(i) * r + j] = mat[size_t(j) * r + i];
        for (int i = 0; i < r; ++i) {
            for (int j = 0; j <= i; ++j) {
                double sum = mat[size_t(i) * r + j];
                const double* ri = mat.data() + size_t(i) * r;
                const double* rj = mat.data() + size_t(j) * r;
                for (int k = 0; k < j; ++k) sum -= ri[k] * rj[k];
                if (i == j) {
                    ensure(sum > 0., "woodbury cholesky pivot");
                    mat[size_t(i) * r + j] = std::sqrt(sum);
                } else {
                    mat[size_t(i) * r + j] = sum / mat[size_t(j) * r + j];
                }
            }
        }
        // Store column-major lower L for cuBLAS dtrsv (`L[i + j*r]` for i >= j)
        for (int i = 0; i < r; ++i)
            for (int j = 0; j <= i; ++j)
                chol_col[size_t(j) * r + i] = mat[size_t(i) * r + j];
    }

    void apply(const Compact& c, const Vec& rhs, Vec& out, Vec& buf) const {
        for (int i = 0; i < n; ++i) out[i] = inv_diag[i] * rhs[i];
        for (int f = 0; f < r; ++f) {
            double s = 0.;
            for (int t = c.starts[f]; t < c.starts[f + 1]; ++t) s += out[c.indices[t]];
            buf[f] = s;
        }
        // L y = v (using column-major lower L: L(i,j) = chol_col[j*r + i])
        for (int j = 0; j < r; ++j) {
            const double yj = buf[j] / chol_col[size_t(j) * r + j];
            buf[j] = yj;
            const double* col = chol_col.data() + size_t(j) * r;
            for (int i = j + 1; i < r; ++i) buf[i] -= col[i] * yj;
        }
        // L^T z = y
        for (int j = r - 1; j >= 0; --j) {
            double s = buf[j];
            const double* col = chol_col.data() + size_t(j) * r;
            for (int i = j + 1; i < r; ++i) s -= col[i] * buf[i];
            buf[j] = s / col[j];
        }
        for (int f = 0; f < r; ++f) {
            const double zf = buf[f];
            for (int t = c.starts[f]; t < c.starts[f + 1]; ++t) {
                const int idx = c.indices[t];
                out[idx] -= inv_diag[idx] * zf;
            }
        }
    }
};

struct Result { Vec x; int steps; double ms; };

template<class Apply>
Result cpu_cg(const Apply& op, const Vec& b) {
    const auto start = Clock::now();
    int n = int(b.size()), steps = 0;
    Vec x(n, 0.), p(b), r(b), q(n);
    double s = dot(b, b), stop = s * tolerance * tolerance;
    while (s > stop && steps < max_steps) {
        op(p, q);
        const double pq = dot(p, q);
        ensure(pq > 0., "not positive definite");
        const double step = s / pq;
        for (int i = 0; i < n; ++i) { x[i] += step * p[i]; r[i] -= step * q[i]; }
        const double next = dot(r, r);
        for (int i = 0; i < n; ++i) p[i] = r[i] + (next / s) * p[i];
        s = next;
        ++steps;
    }
    ensure(steps < max_steps && std::isfinite(s), "CPU CG failure");
    return {std::move(x), steps, elapsed(start)};
}

Result cpu_pcg(const Compact& op, const WoodburyPrecond& pre, const Vec& b) {
    const auto start = Clock::now();
    int n = int(b.size()), steps = 0;
    Vec x(n, 0.), r(b), z(n), q(n), buf(pre.r);
    pre.apply(op, r, z, buf);
    Vec p(z);
    double rz = dot(r, z);
    double stop = dot(b, b) * tolerance * tolerance;
    while (dot(r, r) > stop && steps < max_steps) {
        op(p, q);
        const double pq = dot(p, q);
        ensure(pq > 0., "not positive definite");
        const double step = rz / pq;
        for (int i = 0; i < n; ++i) { x[i] += step * p[i]; r[i] -= step * q[i]; }
        ++steps;
        if (dot(r, r) <= stop) break;
        pre.apply(op, r, z, buf);
        const double rz_next = dot(r, z);
        const double beta = rz_next / rz;
        for (int i = 0; i < n; ++i) p[i] = z[i] + beta * p[i];
        rz = rz_next;
    }
    ensure(steps < max_steps && std::isfinite(rz), "CPU PCG failure");
    return {std::move(x), steps, elapsed(start)};
}

template<class T>
struct Device {
    T* p = nullptr;
    explicit Device(size_t count) { if (count) cu(cudaMalloc(&p, sizeof(T) * count)); }
    explicit Device(const std::vector<T>& host) : Device(host.size()) {
        if (!host.empty()) cu(cudaMemcpy(p, host.data(), host.size() * sizeof(T), cudaMemcpyHostToDevice));
    }
    ~Device() { if (p) cudaFree(p); }
    Device(const Device&) = delete;
    Device& operator=(const Device&) = delete;
};

__device__ double warp_sum(double x) {
    for (int d = 16; d > 0; d >>= 1) x += __shfl_down_sync(0xffffffffu, x, d);
    return x;
}
__device__ double block_sum(double x, double* partial) {
    const int lane = threadIdx.x % 32, warp = threadIdx.x / 32;
    x = warp_sum(x);
    if (lane == 0) partial[warp] = x;
    __syncthreads();
    if (warp == 0) {
        double s = lane < width / 32 ? partial[lane] : 0.;
        s = warp_sum(s);
        if (!lane) partial[0] = s;
    }
    __syncthreads();
    const double out = partial[0];
    __syncthreads();
    return out;
}
__global__ void gather(int n, const int* starts, const int* ids, const double* v,
                       const double* scale, const double* diag, const double* x, double* y) {
    const int lane = threadIdx.x % 32, group = (blockDim.x * blockIdx.x + threadIdx.x) / 32;
    if (group >= n) return;
    double a = 0.;
    for (int j = starts[group] + lane; j < starts[group + 1]; j += 32) a += v[ids[j]];
    a = warp_sum(a);
    if (!lane) y[group] = scale ? a * scale[group] : a + diag[group] * x[group];
}
__global__ void gather_unit(int n, const int* starts, const int* ids, const double* v, double* y) {
    const int lane = threadIdx.x % 32, group = (blockDim.x * blockIdx.x + threadIdx.x) / 32;
    if (group >= n) return;
    double a = 0.;
    for (int j = starts[group] + lane; j < starts[group + 1]; j += 32) a += v[ids[j]];
    a = warp_sum(a);
    if (!lane) y[group] = a;
}
__global__ void gather_sub_scaled(int n, const int* rows, const int* cols, const double* v,
                                  const double* inv_d, double* out) {
    const int lane = threadIdx.x % 32, group = (blockDim.x * blockIdx.x + threadIdx.x) / 32;
    if (group >= n) return;
    double a = 0.;
    for (int j = rows[group] + lane; j < rows[group + 1]; j += 32) a += v[cols[j]];
    a = warp_sum(a);
    if (!lane) out[group] -= inv_d[group] * a;
}
__global__ void scale_vec(int n, const double* a, const double* b, double* out) {
    const int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i < n) out[i] = a[i] * b[i];
}
__global__ void d2f_vec(int n, const double* src, float* dst) {
    const int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i < n) dst[i] = float(src[i]);
}
__global__ void add_f2d_vec(int n, const float* dx, double* x) {
    const int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i < n) x[i] += double(dx[i]);
}
__global__ void residual_vec(int n, const double* b, const double* q, double* r, double* out_rr) {
    __shared__ double partial[width / 32];
    double rr = 0.;
    for (int j = threadIdx.x; j < n; j += width) {
        double v = b[j] - q[j];
        r[j] = v;
        rr += v * v;
    }
    const double total = block_sum(rr, partial);
    if (!threadIdx.x) *out_rr = total;
}

struct State { double sq, stop; int steps, done; };

__global__ void update_cg(int n, State* st, double* p, const double* q, double* x, double* r) {
    __shared__ double partial[width / 32];
    __shared__ State before;
    if (!threadIdx.x) before = *st;
    __syncthreads();
    if (before.done) return;
    double pq = 0.;
    for (int j = threadIdx.x; j < n; j += width) pq += p[j] * q[j];
    const double denom = block_sum(pq, partial);
    if (!(denom > 0.)) { if (!threadIdx.x) st->done = -1; return; }
    const double step = before.sq / denom;
    double rr = 0.;
    for (int j = threadIdx.x; j < n; j += width) {
        x[j] += step * p[j];
        r[j] -= step * q[j];
        rr += r[j] * r[j];
    }
    const double next = block_sum(rr, partial);
    for (int j = threadIdx.x; j < n; j += width) p[j] = r[j] + (next / before.sq) * p[j];
    if (!threadIdx.x) { st->sq = next; st->steps++; st->done = next <= before.stop ? 1 : 0; }
}

// Phase 1 of PCG step: x += (rz/pq)*p, r -= (rz/pq)*q, check ||r||^2 <= stop
__global__ void pcg_step1(int n, State* st, const double* p, const double* q, double* x, double* r) {
    __shared__ double partial[width / 32];
    __shared__ State before;
    if (!threadIdx.x) before = *st;
    __syncthreads();
    if (before.done) return;
    double pq = 0.;
    for (int j = threadIdx.x; j < n; j += width) pq += p[j] * q[j];
    const double denom = block_sum(pq, partial);
    if (!(denom > 0.)) { if (!threadIdx.x) st->done = -1; return; }
    const double step = before.sq / denom;
    double rr = 0.;
    for (int j = threadIdx.x; j < n; j += width) {
        x[j] += step * p[j];
        r[j] -= step * q[j];
        rr += r[j] * r[j];
    }
    const double rr_sum = block_sum(rr, partial);
    if (!threadIdx.x) {
        st->steps++;
        if (rr_sum <= before.stop) st->done = 1;
    }
}

// Phase 2 of PCG step: rz_next = r.z, p = z + (rz_next/rz)*p
__global__ void pcg_step2(int n, State* st, const double* r, const double* z, double* p) {
    __shared__ double partial[width / 32];
    __shared__ State before;
    if (!threadIdx.x) before = *st;
    __syncthreads();
    if (before.done) return;
    double rz_next = 0.;
    for (int j = threadIdx.x; j < n; j += width) rz_next += r[j] * z[j];
    const double next = block_sum(rz_next, partial);
    if (!(next > 0.)) { if (!threadIdx.x) st->done = -1; return; }
    const double beta = next / before.sq;
    for (int j = threadIdx.x; j < n; j += width) p[j] = z[j] + beta * p[j];
    if (!threadIdx.x) st->sq = next;
}

__global__ void pcg_init_p(int n, State* st, const double* r, const double* z, double* p) {
    __shared__ double partial[width / 32];
    double rz = 0.;
    for (int j = threadIdx.x; j < n; j += width) {
        p[j] = z[j];
        rz += r[j] * z[j];
    }
    const double sum = block_sum(rz, partial);
    if (!threadIdx.x) st->sq = sum;
}

struct GpuSolver {
    int n, m, r;
    Device<double> matrix, diag, inv_diag, coeff, tmp;
    Device<double> chol_h, h_buf;
    Device<int> starts, ids, rows, cols, h_rows, h_cols;
    Device<float> a32_src, a32_work, vec32;
    Device<float> sol_work;
    Device<int> dev_info;
    Device<State> state;
    Device<double> x, p, q, r_vec, z_vec, b_dev, rr_dev;
    int sol_lwork = 0;
    cudaStream_t stream{};
    cublasHandle_t handle{};
    cusolverDnHandle_t solver{};
    cudaGraphExec_t graph[3]{}; // 0: dense CG, 1: sparse compact CG, 2: sparse Woodbury PCG

    static std::vector<float> to_float(const Vec& v) {
        std::vector<float> out(v.size());
        for (size_t i = 0; i < v.size(); ++i) out[i] = float(v[i]);
        return out;
    }

    GpuSolver(const Dense& d, const Compact& c, const WoodburyPrecond& pre)
        : n(d.n), m(int(c.coeff.size())), r(c.r),
          matrix(d.a), diag(c.diag), inv_diag(pre.inv_diag), coeff(c.coeff), tmp(m),
          chol_h(pre.chol_col), h_buf(r),
          starts(c.starts), ids(c.indices), rows(c.rows), cols(c.columns),
          h_rows(c.heavy_rows), h_cols(c.heavy_columns),
          a32_src(to_float(d.a)), a32_work(size_t(n) * n), vec32(n), sol_work(1), dev_info(1),
          state(1), x(n), p(n), q(n), r_vec(n), z_vec(n), b_dev(n), rr_dev(1) {
        cu(cudaStreamCreateWithFlags(&stream, cudaStreamNonBlocking));
        blas(cublasCreate(&handle));
        blas(cublasSetStream(handle, stream));
        solver_check(cusolverDnCreate(&solver));
        solver_check(cusolverDnSetStream(solver, stream));
        solver_check(cusolverDnSpotrf_bufferSize(solver, CUBLAS_FILL_MODE_LOWER, n, a32_work.p, n, &sol_lwork));
        cudaFree(sol_work.p);
        sol_work.p = nullptr;
        cu(cudaMalloc(&sol_work.p, sizeof(float) * std::max(1, sol_lwork)));

        cu(cudaMemsetAsync(p.p, 0, n * sizeof(double), stream));
        cu(cudaMemsetAsync(r_vec.p, 0, n * sizeof(double), stream));
        for (int op = 0; op < 3; ++op) {
            if (op == 0) mat_dense(p.p, q.p);
            else mat_compact(p.p, q.p);
            if (op == 2) precond_gpu(r_vec.p, z_vec.p);
            cu(cudaStreamSynchronize(stream));
            cudaGraph_t g{};
            cu(cudaStreamBeginCapture(stream, cudaStreamCaptureModeThreadLocal));
            const int iters = (op == 2) ? pcg_group_size : group_size;
            for (int it = 0; it < iters; ++it) {
                if (op == 0) {
                    mat_dense(p.p, q.p);
                    update_cg<<<1, width, 0, stream>>>(n, state.p, p.p, q.p, x.p, r_vec.p);
                } else if (op == 1) {
                    mat_compact(p.p, q.p);
                    update_cg<<<1, width, 0, stream>>>(n, state.p, p.p, q.p, x.p, r_vec.p);
                } else {
                    mat_compact(p.p, q.p);
                    pcg_step1<<<1, width, 0, stream>>>(n, state.p, p.p, q.p, x.p, r_vec.p);
                    precond_gpu(r_vec.p, z_vec.p);
                    pcg_step2<<<1, width, 0, stream>>>(n, state.p, r_vec.p, z_vec.p, p.p);
                }
            }
            cu(cudaStreamEndCapture(stream, &g));
            cu(cudaGraphInstantiate(&graph[op], g, 0));
            cu(cudaGraphDestroy(g));
        }
    }

    void mat_dense(const double* in, double* out) {
        const double one = 1., zero = 0.;
        blas(cublasDgemv(handle, CUBLAS_OP_N, n, n, &one, matrix.p, n, in, 1, &zero, out, 1));
    }

    // Sparse grouped-indicator operator (238,923 nonzeros vs 9.56M dense entries).
    void mat_compact(const double* in, double* out) {
        gather<<<(m + 7) / 8, width, 0, stream>>>(m, starts.p, ids.p, in, coeff.p, nullptr, nullptr, tmp.p);
        gather<<<(n + 7) / 8, width, 0, stream>>>(n, rows.p, cols.p, tmp.p, nullptr, diag.p, in, out);
    }

    // Sparse GPU Woodbury preconditioner: z = D^{-1} r - D^{-1} Phi_H (L L^T)^{-1} Phi_H^T (D^{-1} r)
    void precond_gpu(const double* rhs, double* out) {
        scale_vec<<<(n + width - 1) / width, width, 0, stream>>>(n, inv_diag.p, rhs, out);
        gather_unit<<<(r + 7) / 8, width, 0, stream>>>(r, starts.p, ids.p, out, h_buf.p);
        blas(cublasDtrsv(handle, CUBLAS_FILL_MODE_LOWER, CUBLAS_OP_N, CUBLAS_DIAG_NON_UNIT, r, chol_h.p, r, h_buf.p, 1));
        blas(cublasDtrsv(handle, CUBLAS_FILL_MODE_LOWER, CUBLAS_OP_T, CUBLAS_DIAG_NON_UNIT, r, chol_h.p, r, h_buf.p, 1));
        gather_sub_scaled<<<(n + 7) / 8, width, 0, stream>>>(n, h_rows.p, h_cols.p, h_buf.p, inv_diag.p, out);
    }

    Result solve_cg_graph(int method, const Vec& b) {
        auto t = Clock::now();
        const auto bytes = n * sizeof(double);
        const double sq = dot(b, b);
        State st{sq, sq * tolerance * tolerance, 0, 0};
        Vec ans(n);
        cu(cudaMemcpyAsync(state.p, &st, sizeof(st), cudaMemcpyHostToDevice, stream));
        cu(cudaMemsetAsync(x.p, 0, bytes, stream));
        cu(cudaMemcpyAsync(p.p, b.data(), bytes, cudaMemcpyHostToDevice, stream));
        cu(cudaMemcpyAsync(r_vec.p, b.data(), bytes, cudaMemcpyHostToDevice, stream));
        for (int first = 0; first < max_steps; first += group_size) {
            cu(cudaGraphLaunch(graph[method], stream));
            cu(cudaMemcpyAsync(&st, state.p, sizeof(st), cudaMemcpyDeviceToHost, stream));
            cu(cudaStreamSynchronize(stream));
            if (st.done) break;
        }
        ensure(st.done == 1 && st.steps < max_steps && std::isfinite(st.sq), "GPU CG failure");
        cu(cudaMemcpyAsync(ans.data(), x.p, bytes, cudaMemcpyDeviceToHost, stream));
        cu(cudaStreamSynchronize(stream));
        return {std::move(ans), st.steps, elapsed(t)};
    }

    Result solve_pcg_graph(const Vec& b) {
        auto t = Clock::now();
        const auto bytes = n * sizeof(double);
        const double bsq = dot(b, b);
        State st{0., bsq * tolerance * tolerance, 0, 0};
        Vec ans(n);
        cu(cudaMemcpyAsync(state.p, &st, sizeof(st), cudaMemcpyHostToDevice, stream));
        cu(cudaMemsetAsync(x.p, 0, bytes, stream));
        cu(cudaMemcpyAsync(r_vec.p, b.data(), bytes, cudaMemcpyHostToDevice, stream));
        precond_gpu(r_vec.p, z_vec.p);
        pcg_init_p<<<1, width, 0, stream>>>(n, state.p, r_vec.p, z_vec.p, p.p);
        for (int first = 0; first < max_steps; first += pcg_group_size) {
            cu(cudaGraphLaunch(graph[2], stream));
            cu(cudaMemcpyAsync(&st, state.p, sizeof(st), cudaMemcpyDeviceToHost, stream));
            cu(cudaStreamSynchronize(stream));
            if (st.done) break;
        }
        ensure(st.done == 1 && st.steps < max_steps && std::isfinite(st.sq), "GPU PCG failure");
        cu(cudaMemcpyAsync(ans.data(), x.p, bytes, cudaMemcpyDeviceToHost, stream));
        cu(cudaStreamSynchronize(stream));
        return {std::move(ans), st.steps, elapsed(t)};
    }

    void require_solver_success(const char* operation) {
        // The API status does not include device-side factorization failures.
        // Inspect the result before consuming the factor or reusing dev_info.
        int info = -1;
        cu(cudaMemcpyAsync(&info, dev_info.p, sizeof(info), cudaMemcpyDeviceToHost, stream));
        cu(cudaStreamSynchronize(stream));
        if (info != 0) throw std::runtime_error(std::string(operation) + " info=" + std::to_string(info));
    }

    // The timed solve includes FP32 factorization and FP64 refinement.
    // Input preparation, graph setup and the subsequent checks are separate.
    Result solve_mixed_cholesky(const Vec& b) {
        auto t = Clock::now();
        const auto bytes = n * sizeof(double);
        const double stop = dot(b, b) * tolerance * tolerance;
        Vec ans(n);
        cu(cudaMemcpyAsync(a32_work.p, a32_src.p, size_t(n) * n * sizeof(float), cudaMemcpyDeviceToDevice, stream));
        cu(cudaMemcpyAsync(b_dev.p, b.data(), bytes, cudaMemcpyHostToDevice, stream));
        cu(cudaMemcpyAsync(r_vec.p, b.data(), bytes, cudaMemcpyHostToDevice, stream));
        cu(cudaMemsetAsync(x.p, 0, bytes, stream));
        solver_check(cusolverDnSpotrf(solver, CUBLAS_FILL_MODE_LOWER, n, a32_work.p, n, sol_work.p, sol_lwork, dev_info.p));
        require_solver_success("Spotrf");
        int steps = 0;
        double rr = 0.;
        for (int s = 1; s <= 10; ++s) {
            d2f_vec<<<(n + width - 1) / width, width, 0, stream>>>(n, r_vec.p, vec32.p);
            solver_check(cusolverDnSpotrs(solver, CUBLAS_FILL_MODE_LOWER, n, 1, a32_work.p, n, vec32.p, n, dev_info.p));
            require_solver_success("Spotrs");
            add_f2d_vec<<<(n + width - 1) / width, width, 0, stream>>>(n, vec32.p, x.p);
            mat_compact(x.p, q.p);
            residual_vec<<<1, width, 0, stream>>>(n, b_dev.p, q.p, r_vec.p, rr_dev.p);
            cu(cudaMemcpyAsync(&rr, rr_dev.p, sizeof(double), cudaMemcpyDeviceToHost, stream));
            cu(cudaStreamSynchronize(stream));
            steps = s;
            if (rr <= stop) break;
        }
        ensure(std::isfinite(rr) && rr <= stop, "GPU mixed Cholesky residual failure");
        cu(cudaMemcpyAsync(ans.data(), x.p, bytes, cudaMemcpyDeviceToHost, stream));
        cu(cudaStreamSynchronize(stream));
        return {std::move(ans), steps, elapsed(t)};
    }

    ~GpuSolver() {
        for (auto g : graph) cudaGraphExecDestroy(g);
        cusolverDnDestroy(solver);
        cublasDestroy(handle);
        cudaStreamDestroy(stream);
    }
};

double max_error(const Vec& a, const Vec& b) {
    ensure(a.size() == b.size(), "size");
    double v = 0.;
    for (size_t i = 0; i < a.size(); ++i) {
        ensure(std::isfinite(a[i]) && std::isfinite(b[i]), "non-finite");
        v = std::max(v, std::abs(a[i] - b[i]));
    }
    return v;
}

double check_basis(const Dense& dense, const Compact& compact) {
    const int n = dense.n;
    Vec u(n, 0.), v(n);
    double worst = 0.;
    for (int i = 0; i < n; ++i) {
        u[i] = 1.;
        compact(u, v);
        u[i] = 0.;
        for (int j = 0; j < n; ++j) {
            const double err = std::abs(dense.a[i * n + j] - v[j]);
            ensure(std::isfinite(err), "basis");
            worst = std::max(worst, err);
        }
    }
    ensure(worst <= 1.e-12, "compact operator mismatch");
    return worst;
}

// Exact O(92) primal feature-space inference for K2 using flat open-addressing hash map!
Vec predict_primal(const Data& data, const Vec& x) {
    double const_w = 0.;
    FlatMap single_w(8192);
    FlatMap pair_w(131072);
    for (size_t i = 0; i < x.size(); ++i) {
        const double a = x[i];
        const auto& k = data.train[i];
        const_w += a;
        for (int j = 0; j < D; ++j) {
            single_w.add((uint64_t(j) << 16) | uint64_t(k[j]), a);
            for (int l = j + 1; l < D; ++l) {
                uint64_t pk = (uint64_t(j) << 40) | (uint64_t(k[j]) << 24) |
                              (uint64_t(l) << 16) | uint64_t(k[l]);
                pair_w.add(pk, a);
            }
        }
    }
    const double single_scale = (D - 1) * unit;
    const double base = data.mean + const_w * single_scale;
    Vec out;
    out.reserve(data.test.size());
    for (const auto& k : data.test) {
        double s = base;
        for (int j = 0; j < D; ++j) {
            s += single_w.find((uint64_t(j) << 16) | uint64_t(k[j])) * single_scale;
            for (int l = j + 1; l < D; ++l) {
                uint64_t pk = (uint64_t(j) << 40) | (uint64_t(k[j]) << 24) |
                              (uint64_t(l) << 16) | uint64_t(k[l]);
                s += pair_w.find(pk) * unit;
            }
        }
        out.push_back(s);
    }
    return out;
}

Vec predict_naive(const Data& data, const Vec& x) {
    Vec out;
    out.reserve(data.test.size());
    for (const auto& key : data.test) {
        double value = 0.;
        for (size_t i = 0; i < x.size(); ++i) value += kernel(key, data.train[i]) * x[i];
        out.push_back(data.mean + value);
    }
    return out;
}

double verify_residual(const Dense& d, const Vec& x, const Vec& b) {
    Vec y(b.size());
    d(x, y);
    for (size_t j = 0; j < b.size(); ++j) y[j] -= b[j];
    double residual = std::sqrt(dot(y, y) / dot(b, b));
    ensure(residual < 1.e-7, "actual residual");
    return residual;
}
} // namespace

int main(int argc, char** argv) try {
    ensure(argc == 5, "pass masked.csv timings.csv predictions.csv repeats");
    const auto data = load(argv[1]);
    std::ofstream times(argv[2]), pred(argv[3]);
    ensure(bool(times) && bool(pred), "output");
    const int repeats = std::stoi(argv[4]);
    ensure(repeats >= 1 && repeats <= 21, "repeats");
    times << "trial,method,steps,ms,residual,max_error\n" << std::setprecision(16);
    pred << "method,test_row,prediction\n" << std::setprecision(17);

    auto t = Clock::now();
    Dense dense(data.train);
    double td = elapsed(t);
    t = Clock::now();
    Compact compact(data.train);
    double tc = elapsed(t);
    t = Clock::now();
    WoodburyPrecond precond(compact);
    double tp = elapsed(t);
    auto worst = check_basis(dense, compact);
    std::cout << std::setprecision(12)
              << "n=" << dense.n << " dense_entries=" << dense.a.size()
              << " raw_columns=" << compact.original << " merged_nonsingleton=" << compact.coeff.size()
              << " incidences=" << compact.indices.size() << " heavy_r=" << compact.r
              << " basis_max_error=" << worst << "\n"
              << "dense_build_ms=" << td << " compact_build_ms=" << tc
              << " precond_build_ms=" << tp << std::endl;

    t = Clock::now();
    cu(cudaSetDevice(0));
    GpuSolver gpu(dense, compact, precond);
    cu(cudaDeviceSynchronize());
    std::cout << "gpu_joint_setup_ms=" << elapsed(t) << " cg_group=" << group_size
              << " pcg_group=" << pcg_group_size << std::endl;

    constexpr int NM = 7;
    const char* names[NM]{"cpu_dense", "cpu_compact", "cpu_pcg", "cuda_dense", "cuda_compact", "cuda_pcg", "cuda_mixed"};
    Vec reference;
    std::array<Vec, NM> known;
    for (int trial = -1; trial < repeats; ++trial) {
        for (int j = 0; j < NM; ++j) {
            const int method = trial < 0 ? j : (trial + j) % NM;
            Result res{};
            if (method == 0) res = cpu_cg(dense, data.b);
            else if (method == 1) res = cpu_cg(compact, data.b);
            else if (method == 2) res = cpu_pcg(compact, precond, data.b);
            else if (method == 3) res = gpu.solve_cg_graph(0, data.b);
            else if (method == 4) res = gpu.solve_cg_graph(1, data.b);
            else if (method == 5) res = gpu.solve_pcg_graph(data.b);
            else res = gpu.solve_mixed_cholesky(data.b);

            const double rel = verify_residual(dense, res.x, data.b);
            const Vec held = predict_primal(data, res.x);
            if (trial == -1 && method == 0) {
                const Vec naive = predict_naive(data, res.x);
                ensure(max_error(held, naive) < 1.e-8, "primal predict mismatch");
            }
            if (reference.empty()) reference = held;
            const double err = max_error(reference, held);
            ensure(err < .001, "prediction discrepancy");
            if (trial == -1) {
                known[method] = held;
                for (size_t i = 0; i < held.size(); ++i)
                    pred << names[method] << "," << i << "," << held[i] << "\n";
            } else {
                ensure(max_error(known[method], held) < .001, "repeat mismatch");
            }
            times << trial << "," << names[method] << "," << res.steps << "," << res.ms << "," << rel << "," << err << std::endl;
            std::cout << trial << " " << names[method] << " iterations=" << res.steps
                      << " ms=" << res.ms << " residual=" << rel << " max_error=" << err << std::endl;
        }
    }
    return 0;
} catch (const std::exception& e) {
    std::cerr << e.what() << "\n";
    return 1;
}
