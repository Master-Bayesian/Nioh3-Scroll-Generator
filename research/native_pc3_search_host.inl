// Shared host validation and result handling for the two independent DLLs.
#include "native_pc3_search_abi.h"
#include <algorithm>
#include <array>
#include <cmath>
#include <cstring>

namespace pc3_host {
using U = uint32_t;
using Wide = uint64_t;
constexpr U header_words = 16 + 2 * PC3_SECTION_COUNT;
constexpr U counters = 7;
constexpr U lanes = 64;
constexpr U dispatch_limit = 524288;

struct Plan {
    const U* words;
    U size;
    U offset(U section) const { return words[16 + 2 * section]; }
    U count(U section) const { return words[17 + 2 * section]; }
    const U* row(U section, U index = 0) const {
        return words + words[16 + 2 * section] + PC3_SECTION_STRIDES[section] * index;
    }
    bool sections() const {
        std::array<std::pair<U, U>, PC3_SECTION_COUNT> ranges{};
        for (U i = 0; i < PC3_SECTION_COUNT; ++i) {
            const U offset = words[16 + 2 * i], n = count(i);
            if (!n) {
                if (offset) return false;
                continue;
            }
            if (offset < header_words || offset >= size ||
                n > (size - offset) / PC3_SECTION_STRIDES[i]) return false;
            ranges[i] = {offset, offset + n * PC3_SECTION_STRIDES[i]};
        }
        std::sort(ranges.begin(), ranges.end());
        U end = header_words;
        for (auto [first, last] : ranges) {
            if (!last) continue;
            if (first < end) return false;
            end = last;
        }
        return true;
    }
};

inline bool finite(U bits, bool positive = false) {
    float value;
    std::memcpy(&value, &bits, sizeof(value));
    return std::isfinite(value) && (!positive || value > 0.0f);
}

inline bool slice(U offset, U count, U bound) {
    return offset <= bound && count <= bound - offset;
}

inline Wide compute_family_end(const Plan& p) {
    if (p.words[10] == 1) {
        return Wide(p.count(Pc3PivotWords)) * 65536;
    }
    Wide family_end = 0;
    for (U i = 0; i < p.count(Pc3PivotFamilies); ++i) {
        family_end += Wide(p.row(Pc3PivotFamilies, i)[1]) * 65536;
    }
    return family_end;
}

inline U validate_window_bounds(Wide family_end, bool filtering, Wide start, Wide stop) {
    if (start > stop || stop - start > PC3_MAX_WINDOW_TRIALS) return Pc3Invalid;
    if (!filtering && stop > family_end) return Pc3Invalid;
    return Pc3Ok;
}

inline U validate(const Plan& p, bool filtering, Wide start, Wide stop, Wide* out_family_end = nullptr) {
    const U* h = p.words;
    if (!h || p.size < header_words || p.size > PC3_MAX_PLAN_WORDS) return Pc3Invalid;
    if (h[0] != PC3_SEED_SEARCH_ABI || (h[2] != 1 && h[2] != 2)) return Pc3Unsupported;
    const U flags = h[13];
    const bool has_ticket = (flags & (PC3_PLAN_FLAG_R5_REVISION | PC3_PLAN_FLAG_MASTERPIECE_UPGRADE)) != 0;
    if (h[1] != p.size || h[12] != PC3_SECTION_COUNT || (flags & ~255u) ||
        (!has_ticket && (h[14] || h[15])) ||
        (has_ticket && (!finite(h[14]) || !finite(h[15]))) ||
        !p.sections() || start > stop ||
        stop - start > PC3_MAX_WINDOW_TRIALS || h[3] > 65535 ||
        h[4] < 1 || h[4] > 5 || h[5] < 1 || h[5] > 4 ||
        h[6] < 3 || h[6] > 5 || h[7] > 65535) return Pc3Invalid;
    if ((flags & PC3_PLAN_FLAG_R5_REVISION) && h[6] != 5) return Pc3Invalid;
    if ((flags & PC3_PLAN_FLAG_MASTERPIECE_UPGRADE) && h[6] == 5) return Pc3Invalid;
    if (h[3] == PC3_CALAMITY) {
        if (h[4] != 5 || h[5] != 4 ||
            !((h[8] == 2 && h[9] == 0x10000000u) || (h[8] == 4 && h[9] == 0x30000000u)))
            return Pc3Invalid;
    } else if (h[8] != 1 || h[9]) {
        return Pc3Invalid;
    }

    const bool grace = (flags & PC3_PLAN_FLAG_HAS_GRACE) != 0;
    const bool mp_upgrade = (flags & PC3_PLAN_FLAG_MASTERPIECE_UPGRADE) != 0;
    const bool mp_check = (flags & PC3_PLAN_FLAG_MASTERPIECE_CHECK) != 0;
    const bool r5_rev = (flags & PC3_PLAN_FLAG_R5_REVISION) != 0;
    const bool needs_grace_table = grace || mp_upgrade;
    if (p.count(Pc3Config) != 1 || p.count(Pc3Grace) != (needs_grace_table ? 65536u : 0u) ||
        (p.count(Pc3PrimaryLookups) && p.count(Pc3PrimaryLookups) != 131072u) ||
        !p.count(Pc3Effects) || p.count(Pc3Effects) > PC3_MAX_EFFECT_ROWS ||
        p.count(Pc3Categories) > 32 || !p.count(Pc3Modes) || p.count(Pc3Modes) > PC3_MAX_MODE_ROWS ||
        !p.count(Pc3Terrain) || p.count(Pc3Terrain) > PC3_MAX_TERRAIN_ROWS ||
        p.count(Pc3Enemies) > PC3_MAX_ENEMY_ROWS || p.count(Pc3EnemyTraits) != p.count(Pc3Enemies) ||
        p.count(Pc3Rules) > PC3_MAX_RULE_ROWS || p.count(Pc3BlockedKeys) > PC3_MAX_RULE_ROWS)
        return Pc3Invalid;
    const U* c = p.row(Pc3Config);
    const U mp_cut = c[15] & 0xFFFFu;
    const U ticket_cap = c[15] >> 16;
    if (c[0] < 2 || c[0] > PC3_MAX_SLOTS - U(h[6] == 3) || c[1] > 65536 ||
        c[9] > 255 || c[10] == 0 || c[10] > c[11] || c[11] > 255 ||
        (!mp_check && mp_cut != 0) || mp_cut > 10000 ||
        (!has_ticket && ticket_cap != 0) || ticket_cap > 10000)
        return Pc3Invalid;
    for (U i = 2; i <= 8; ++i) if (c[i] > 10000) return Pc3Invalid;
    if ((flags & PC3_PLAN_FLAG_R4_PRIMARY_PIVOT) &&
        (h[6] != 4 || h[5] < 3 || h[10] != 1 || !grace || c[0] != 5 || c[1] != 1 ||
         !p.count(Pc3PrimaryLookups))) return Pc3Invalid;
    const U rolls = p.count(Pc3RollTables);
    if (c[12] > 10000 || rolls < 65536 || (rolls - 65536) % 2116 ||
        c[13] >= (rolls - 65536) / 2116 ||
        ((h[6] == 4 || r5_rev) && c[14] >= (rolls - 65536) / 2116)) return Pc3Invalid;
    for (U i = 0; i < rolls; ++i)
        if (*p.row(Pc3RollTables, i) > (i < 65536 ? 45u : 255u)) return Pc3Invalid;

    Wide family_end = 0;
    if (h[10] == 1) {
        if ((h[11] & 1u) == 0 || h[11] > 65535 || p.count(Pc3PivotWords) > 65536 ||
            p.count(Pc3PromotionRanges) || p.count(Pc3PivotFamilies) > 1) return Pc3Invalid;
        if (p.count(Pc3PivotFamilies)) {
            const U* f = p.row(Pc3PivotFamilies);
            if (f[0] || f[1] != p.count(Pc3PivotWords) || (f[2] != 0 && f[2] != 1) ||
                f[3] || f[4] || f[5] || f[6] || f[7]) return Pc3Invalid;
        }
        for (U i = 0; i < p.count(Pc3PivotWords); ++i) {
            const U* x = p.row(Pc3PivotWords, i);
            if (*x > 65535 || (i && x[-1] >= x[0])) return Pc3Invalid;
        }
        family_end = Wide(p.count(Pc3PivotWords)) * 65536;
    } else if (h[10] == 2) {
        if (h[11] > 65535 || !p.count(Pc3PivotFamilies)) return Pc3Invalid;
        for (U i = 0; i < p.count(Pc3PivotFamilies); ++i) {
            const U* f = p.row(Pc3PivotFamilies, i);
            if (!f[1] || f[1] > 65536 || !slice(f[0], f[1], p.count(Pc3PivotWords)) ||
                !f[2] || f[2] > 64 || !f[3] || f[3] > f[2] ||
                !f[5] || !slice(f[4], f[5], p.count(Pc3PromotionRanges)) || f[6] || f[7])
                return Pc3Invalid;
            for (U j = 0; j < f[1]; ++j) {
                const U* x = p.row(Pc3PivotWords, f[0] + j);
                if (*x > 65535 || (j && x[-1] >= x[0])) return Pc3Invalid;
            }
            for (U j = 0; j < f[5]; ++j) {
                const U* x = p.row(Pc3PromotionRanges, f[4] + j);
                if ((x[0] & 65535u) > (x[0] >> 16) ||
                    (j && (x[-1] >> 16) >= (x[0] & 65535u))) return Pc3Invalid;
            }
            family_end += Wide(f[1]) * 65536;
        }
    } else {
        return Pc3Invalid;
    }
    if (!filtering && stop > family_end) return Pc3Invalid;
    if (out_family_end) *out_family_end = family_end;

    std::array<bool, 65536> ids{};
    std::array<bool, 32> categories{};
    Wide allocator_total = 1;
    for (U i = 0; i < p.count(Pc3Categories); ++i) {
        const U* row = p.row(Pc3Categories, i);
        if (row[0] >= 32 || categories[row[0]] || row[1] > 255 || row[2] > 255 ||
            row[10] > 255 || (h[6] != 4 && !r5_rev && row[10])) return Pc3Invalid;
        categories[row[0]] = true;
        allocator_total += *std::max_element(row + 3, row + 10);
    }
    if (allocator_total > PC3_NONE) return Pc3Invalid;
    for (U section = Pc3FillWeights; section <= Pc3FillCategories; ++section) {
        if (!p.count(section)) continue;
        if (p.count(section) != p.count(Pc3Effects)) return Pc3Invalid;
        if (section == Pc3FillCategories && h[6] != 4) return Pc3Invalid;
        if (section == Pc3FillWeights && h[6] != 4 && !r5_rev) return Pc3Invalid;
        if (section == Pc3RevealWeights && h[6] != 4 && !(flags & PC3_PLAN_FLAG_FIRST_CLEAR_REVEAL))
            return Pc3Invalid;
    }
    Wide weight_totals[5] = {1,1,1,1,1};
    for (U i = 0; i < p.count(Pc3Effects); ++i) {
        const U* row = p.row(Pc3Effects, i);
        if (row[0] > 65535 || ids[row[0]] || row[1] > 65535 || row[2] >= 32 ||
            row[5] > 255 || (row[5] & 63u) >= 32 || row[6] > 255 ||
            (row[7] & ~3u) || row[11] ||
            (p.count(Pc3FillCategories) && (*p.row(Pc3FillCategories,i) > 255 ||
                (*p.row(Pc3FillCategories,i) & 63u) >= 32))) return Pc3Invalid;
        ids[row[0]] = true;
        for (U j = 0; j < 3; ++j) weight_totals[j] += row[8+j];
        if (p.count(Pc3FillWeights)) weight_totals[3] += *p.row(Pc3FillWeights,i);
        if (p.count(Pc3RevealWeights)) weight_totals[4] += *p.row(Pc3RevealWeights,i);
    }
    for (Wide total : weight_totals) if (total > PC3_NONE) return Pc3Invalid;
    if ((h[6] == 3 || mp_check) && !ids[1]) return Pc3Invalid;
    for (U i = 0; i < p.count(Pc3Grace); ++i) {
        const U raw = *p.row(Pc3Grace, i);
        if (grace && mp_upgrade) {
            const U lo = raw & 0xFFFFu;
            const U hi = raw >> 16;
            if (!ids[lo] || !ids[hi]) return Pc3Invalid;
        } else {
            if (raw > 65535 || !ids[raw]) return Pc3Invalid;
        }
    }
    for (U i = 0; i < p.count(Pc3PrimaryLookups); ++i) {
        const U id = *p.row(Pc3PrimaryLookups, i);
        if (id > 65535 || !ids[id]) return Pc3Invalid;
    }

    bool mode_ids[256] = {}, terrain_ids[256] = {};
    double max_budget = 0.0;
    double min_cost = INFINITY;
    for (U i = 0; i < p.count(Pc3Modes); ++i) {
        const U* r = p.row(Pc3Modes,i);
        if (r[0] > 255 || mode_ids[r[0]] || r[1] > 2 || r[7] > 1) return Pc3Invalid;
        mode_ids[r[0]] = true;
        for (U j=2; j<=6; ++j) {
            if (!finite(r[j])) return Pc3Invalid;
            float budget;
            std::memcpy(&budget, r+j, sizeof(budget));
            max_budget = std::max(max_budget, double(budget));
        }
    }
    for (U i = 0; i < p.count(Pc3Terrain); ++i) {
        const U* r = p.row(Pc3Terrain,i);
        if (r[0] > 255 || terrain_ids[r[0]] || r[1] > 65535 || r[2] > 65535 ||
            r[3] > 255 || r[4] > 65535 || r[5] > 65535) return Pc3Invalid;
        terrain_ids[r[0]] = true;
    }
    const U* keys = p.row(Pc3BlockedKeys);
    for (U i = 0; i < p.count(Pc3BlockedKeys); ++i)
        if (keys[i] > 65535 || (i && keys[i-1] >= keys[i])) return Pc3Invalid;
    for (U i = 0; i < p.count(Pc3Enemies); ++i) {
        const U* r = p.row(Pc3Enemies,i);
        const U dense = r[3];
        const U* expected = std::lower_bound(keys,keys+p.count(Pc3BlockedKeys),r[2]);
        const bool indexed = expected != keys+p.count(Pc3BlockedKeys) && *expected == r[2];
        if (!finite(r[1],true) || r[2] > 65535 || r[4] > 65535 || r[5] > 255 || r[7] ||
            *p.row(Pc3EnemyTraits,i) > 7 ||
            (indexed ? dense != U(expected-keys) : dense != PC3_NONE))
            return Pc3Invalid;
        float cost;
        std::memcpy(&cost, r+1, sizeof(cost));
        min_cost = std::min(min_cost, double(cost));
        const U selector = (r[6] >> 8) & 255;
        if (selector && selector != c[9]) return Pc3Unsupported;
    }
    if ((h[13] & PC3_PLAN_FLAG_TOTAL_AUXILIARY) && 2.0*max_budget/min_cost >= 65536.0)
        return Pc3Invalid;
    for (U i = 0; i < p.count(Pc3Rules); ++i) {
        const U* r = p.row(Pc3Rules,i);
        if (r[0] > 65535 || !finite(r[1]) || r[2] > 65535 || r[3] > 255 ||
            r[4] > 65535 || r[5] > 65535 || r[6] > 3) return Pc3Invalid;
    }
    for (U i = 0; i < p.count(Pc3Positions); ++i) {
        const U* r = p.row(Pc3Positions,i);
        if (r[0] > 255 || r[1] > 65535 || r[2] > 255 || r[3] > 65535) return Pc3Invalid;
    }
    for (U i = 0; i < p.count(Pc3CriteriaGroups); ++i) {
        const U* r = p.row(Pc3CriteriaGroups,i);
        const U max_scope = r[0] == 9 ? 2u : (r[0] == 1 ? 1u : 0u);
        if (!r[0] || r[0] > 11 || r[1] > max_scope ||
            !slice(r[2], r[3], p.count(Pc3Alternatives))) return Pc3Invalid;
        for (U j = 0; j < r[3]; ++j) {
            const U* a = p.row(Pc3Alternatives,r[2]+j);
            if (a[1] > 255 || (r[0] == 10 ? (a[2] & ~0x101u) != 0 : a[2] != 0))
                return Pc3Invalid;
        }
    }
    return Pc3Ok;
}

struct Dispatch {
    U family, flat, count, offset;
    U capacity, filtering, reserved0, reserved1;
};
static_assert(sizeof(Dispatch) == 32);

inline Dispatch dispatch(const Plan& plan, Wide start, Wide stop, Wide interval_start,
                         U capacity, bool filtering) {
    U family = 0;
    Wide base = 0, end = stop;
    if (!filtering && plan.words[10] == 2) {
        for (;;) {
            end = base + Wide(plan.row(Pc3PivotFamilies, family)[1]) * 65536;
            if (start < end) break;
            ++family;
            base = end;
        }
    }
    return {family, U(start-base), U(std::min({stop-start,end-start,Wide(dispatch_limit)})),
            U(start-interval_start), capacity, U(filtering), 0, 0};
}

inline bool begin(Pc3PageInfo* info, U backend) {
    if (!info || info->struct_bytes != sizeof(Pc3PageInfo)) return false;
    *info = {};
    info->struct_bytes = sizeof(Pc3PageInfo);
    info->backend = backend;
    info->native_stage = Pc3Validate;
    return true;
}

inline bool window(const Pc3Window* w, const Pc3Hit* hits) {
    return w && w->struct_bytes == sizeof(Pc3Window) && !w->reserved &&
        w->output_capacity <= PC3_MAX_WINDOW_TRIALS && (hits || !w->output_capacity);
}

inline U complete(Pc3PageInfo& info, Wide start, Wide stop, U capacity, const U* stats) {
    info.native_stage = Pc3NoStage;
    info.total_hits = stats[0];
    info.scanned_trials = stop - start;
    info.natural_count = stats[1];
    info.grace_attempt_terrain_count = stats[2];
    info.effect_count = stats[3];
    info.enemy_rule_count = stats[4];
    info.occurrence_count = stats[5];
    if (stats[6]) {
        info.fault_flat_plus_one = start + Wide(PC3_NONE - stats[6]) + 1;
        return Pc3EvaluationFault;
    }
    return info.total_hits > capacity ? Pc3Overflow : Pc3Ok;
}

inline bool probe_answers(const U* observed) {
    return observed[0] == 250 && observed[1] == 176 &&
        observed[2] == 1073725440u && observed[3] == 0x01234567u;
}

inline void caps(Pc3Caps& out, U backend) {
    out = {sizeof(Pc3Caps), backend, 3,
           15 | PC3_FEATURE_CALAMITY_PATH_REVEAL | PC3_FEATURE_FULL_PROJECTION,
           PC3_MAX_ENEMY_ROWS, PC3_MAX_RULE_ROWS, PC3_MAX_WINDOW_TRIALS, 0};
}
} // namespace pc3_host
