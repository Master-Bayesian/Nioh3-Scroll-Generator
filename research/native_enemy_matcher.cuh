#pragma once

#include <cstdint>

#pragma pack(push, 1)
struct EnemyCandidateInput {
    std::uint32_t lookup_key;
    float cost;
    std::uint16_t scratch_rule_key;
    std::uint16_t terrain_mask;
    std::uint8_t playthrough_mask;
    std::uint8_t linked_group;
    std::uint8_t selector;
    std::uint8_t role;
    std::uint8_t terrain_class;
    std::uint8_t parameter_type;
};

struct EnemyTerrainInput {
    std::uint16_t marker_2c;
    std::uint16_t flags_2e;
    std::uint8_t terrain_class;
};

struct EnemyContextInput {
    std::uint8_t mode;
    std::uint8_t branch_class;
    float budgets[5];
};
#pragma pack(pop)

static_assert(sizeof(EnemyCandidateInput) == 18, "enemy candidate ABI changed");
static_assert(sizeof(EnemyTerrainInput) == 5, "enemy terrain ABI changed");
static_assert(sizeof(EnemyContextInput) == 22, "enemy context ABI changed");

namespace native_enemy_matcher {

constexpr std::uint8_t kMissingParameterType = 0xFFu;
constexpr std::uint32_t kMaximumEnemyRows = 512u;
constexpr std::uint32_t kMaximumCriteriaGroups = 32u;
constexpr std::uint32_t kMaximumReplacementRows = 64u;
constexpr std::uint32_t kMaximumGroupSelections = 16u;

__host__ __device__ float subtract_f32(float left, float right) {
#if defined(__CUDA_ARCH__)
    return __fsub_rn(left, right);
#else
    volatile float result = left - right;
    return result;
#endif
}

__host__ __device__ std::uint32_t descriptor_seed(std::uint32_t seed) {
    return ((seed & kAuxiliaryModeSeedMaskHigh) << 4u) |
        ((seed >> 3u) & kAuxiliaryModeSeedMaskLow);
}

__host__ __device__ int active_budget_count(const EnemyContextInput& context) {
    int count = 0;
    while (count < 5 && context.budgets[count] > 0.0f) {
        ++count;
    }
    return count;
}

__host__ __device__ int choose_context(
    std::uint32_t displayed_seed,
    int mode_threshold,
    const EnemyContextInput* contexts,
    std::uint32_t context_count) {
    std::uint32_t state = derive_auxiliary_mode_seed(displayed_seed);
    state = lcg_step(state);
    const int first_roll = roll_10000_from_u16(
        static_cast<std::uint16_t>(state >> 16u));
    std::uint8_t branch_class = 2u;
    if (first_roll >= mode_threshold) {
        state = lcg_step(state);
        branch_class = random_index_from_u16(
            static_cast<std::uint16_t>(state >> 16u), 2u) == 0u ? 1u : 0u;
    }
    std::uint32_t matching_count = 0u;
    for (std::uint32_t index = 0u; index < context_count; ++index) {
        if (contexts[index].branch_class == branch_class) {
            ++matching_count;
        }
    }
    if (matching_count == 0u) {
        return -1;
    }
    state = lcg_step(state);
    std::uint32_t selected = random_index_from_u16(
        static_cast<std::uint16_t>(state >> 16u), matching_count);
    for (std::uint32_t index = 0u; index < context_count; ++index) {
        if (contexts[index].branch_class != branch_class) {
            continue;
        }
        if (selected == 0u) {
            return static_cast<int>(index);
        }
        --selected;
    }
    return -1;
}

struct DescriptorState {
    std::uint8_t selector;
    bool flag_21;
    bool flag_22;
    bool flag_23;
};

__host__ __device__ DescriptorState generate_descriptor(
    std::uint32_t displayed_seed,
    std::uint8_t branch_class,
    const int* flag_thresholds,
    int selector_threshold,
    std::uint8_t selector_value) {
    std::uint32_t state = descriptor_seed(displayed_seed);
    bool flags[3] = {false, false, false};
    for (int index = 0; index < 3; ++index) {
        state = lcg_step(state);
        flags[index] = flag_thresholds[index] > roll_10000_from_u16(
            static_cast<std::uint16_t>(state >> 16u));
    }
    std::uint8_t selector = 0u;
    if (branch_class != 0u) {
        state = lcg_step(state);
        if (selector_threshold > roll_10000_from_u16(
                static_cast<std::uint16_t>(state >> 16u))) {
            selector = selector_value;
        }
    }
    return DescriptorState{selector, flags[0], flags[1], flags[2]};
}

__host__ __device__ bool terrain_gate_accepts(
    const EnemyCandidateInput& row,
    const EnemyTerrainInput& terrain) {
    for (int bit = 0; bit < 3; ++bit) {
        if ((row.terrain_mask & (1u << bit)) == 0u) {
            continue;
        }
        const bool blocked = bit == 0
            ? terrain.marker_2c != 0u
            : ((terrain.flags_2e >> (bit - 1)) & 1u) != 0u;
        if (blocked) {
            return false;
        }
    }
    return true;
}

__host__ __device__ bool parameter_gate_accepts(
    const EnemyCandidateInput& row,
    bool descriptor_flag_22) {
    if (row.parameter_type == kMissingParameterType) {
        return true;
    }
    const bool neutral = row.parameter_type == 0u || row.parameter_type == 3u;
    if (descriptor_flag_22) {
        return neutral;
    }
    if (!neutral) {
        return true;
    }
    return row.role == 4u || row.role == 5u;
}

__host__ __device__ bool base_candidate_accepts(
    const EnemyCandidateInput& row,
    std::uint8_t playthrough,
    const EnemyTerrainInput& terrain,
    const DescriptorState& descriptor) {
    if ((row.playthrough_mask & (1u << (playthrough - 1u))) == 0u) {
        return false;
    }
    if (descriptor.selector != 0u && row.role != 4u && row.role != 5u &&
        row.selector != descriptor.selector) {
        return false;
    }
    if (descriptor.flag_21 && row.terrain_class != 0u &&
        row.terrain_class != terrain.terrain_class) {
        return false;
    }
    return parameter_gate_accepts(row, descriptor.flag_22) &&
        terrain_gate_accepts(row, terrain);
}

__host__ __device__ bool pool_role_accepts(
    std::uint8_t role,
    int pool_kind) {
    switch (pool_kind) {
        case 0: return role == 4u;
        case 1: return role == 5u;
        case 2: return role != 4u && role != 5u;
        case 3: return role != 4u && role != 5u && role != 0u && role != 2u;
        case 4: return role != 4u && role != 5u && (role == 0u || role == 2u);
        default: return false;
    }
}

__host__ __device__ void mark_enemy_constraints(
    std::uint32_t lookup_key,
    const std::uint32_t* criterion_keys,
    const std::uint16_t* group_offsets,
    std::uint32_t group_count,
    std::uint32_t& matched_mask) {
    for (std::uint32_t group = 0u; group < group_count; ++group) {
        if ((matched_mask & (1u << group)) != 0u) {
            continue;
        }
        for (std::uint32_t index = group_offsets[group];
             index < group_offsets[group + 1u]; ++index) {
            if (criterion_keys[index] == lookup_key) {
                matched_mask |= 1u << group;
                break;
            }
        }
    }
}

__host__ __device__ int select_ticket_candidate(
    const EnemyCandidateInput* rows,
    std::uint32_t row_count,
    std::uint8_t playthrough,
    const EnemyTerrainInput& terrain,
    const DescriptorState& descriptor,
    int pool_kind,
    float budget,
    std::uint16_t ticket) {
    std::uint32_t count = 0u;
    for (std::uint32_t index = 0u; index < row_count; ++index) {
        const EnemyCandidateInput& row = rows[index];
        if (base_candidate_accepts(row, playthrough, terrain, descriptor) &&
            pool_role_accepts(row.role, pool_kind) && row.cost <= budget) {
            ++count;
        }
    }
    if (count == 0u) {
        return -1;
    }
    std::uint32_t selected = ticket % count;
    for (std::uint32_t index = 0u; index < row_count; ++index) {
        const EnemyCandidateInput& row = rows[index];
        if (!base_candidate_accepts(row, playthrough, terrain, descriptor) ||
            !pool_role_accepts(row.role, pool_kind) || row.cost > budget) {
            continue;
        }
        if (selected == 0u) {
            return static_cast<int>(index);
        }
        --selected;
    }
    return -1;
}

__host__ __device__ std::uint32_t build_replacements(
    int selected_index,
    const EnemyCandidateInput* rows,
    std::uint32_t row_count,
    std::uint8_t playthrough,
    const EnemyTerrainInput& terrain,
    const DescriptorState& descriptor,
    std::uint16_t* replacements) {
    if (selected_index < 0) {
        return 0u;
    }
    replacements[0] = static_cast<std::uint16_t>(selected_index);
    std::uint32_t count = 1u;
    const std::uint8_t linked_group = rows[selected_index].linked_group;
    if (linked_group == 0u) {
        return count;
    }
    for (std::uint32_t index = 0u; index < row_count; ++index) {
        if (static_cast<int>(index) == selected_index) {
            continue;
        }
        const EnemyCandidateInput& row = rows[index];
        if (count < kMaximumReplacementRows && row.linked_group == linked_group &&
            base_candidate_accepts(row, playthrough, terrain, descriptor) &&
            pool_role_accepts(row.role, 2)) {
            replacements[count++] = static_cast<std::uint16_t>(index);
        }
    }
    return count;
}

__host__ __device__ int mapped_general_row(
    std::uint32_t source_index,
    std::uint32_t& role_02_ordinal,
    const EnemyCandidateInput* rows,
    const std::uint16_t* replacements,
    std::uint32_t replacement_count) {
    const EnemyCandidateInput& source = rows[source_index];
    if ((source.role == 0u || source.role == 2u) && replacement_count != 0u) {
        const int mapped = replacements[role_02_ordinal % replacement_count];
        ++role_02_ordinal;
        return mapped;
    }
    return static_cast<int>(source_index);
}

__host__ __device__ int choose_budget_candidate(
    const EnemyCandidateInput* rows,
    std::uint32_t row_count,
    std::uint8_t playthrough,
    const EnemyTerrainInput& terrain,
    const DescriptorState& descriptor,
    int pool_kind,
    float remaining,
    bool prefer_maximum_cost,
    std::uint32_t local_state,
    const std::uint16_t* replacements,
    std::uint32_t replacement_count) {
    float maximum_cost = -1.0f;
    if (prefer_maximum_cost) {
        std::uint32_t role_02_ordinal = 0u;
        for (std::uint32_t source_index = 0u; source_index < row_count; ++source_index) {
            const EnemyCandidateInput& source = rows[source_index];
            if (!base_candidate_accepts(source, playthrough, terrain, descriptor) ||
                !pool_role_accepts(source.role, pool_kind)) {
                continue;
            }
            const int mapped_index = pool_kind == 2
                ? mapped_general_row(
                    source_index,
                    role_02_ordinal,
                    rows,
                    replacements,
                    replacement_count)
                : static_cast<int>(source_index);
            const float cost = rows[mapped_index].cost;
            if (cost <= remaining && cost > maximum_cost) {
                maximum_cost = cost;
            }
        }
    }

    std::uint32_t count = 0u;
    std::uint32_t role_02_ordinal = 0u;
    for (std::uint32_t source_index = 0u; source_index < row_count; ++source_index) {
        const EnemyCandidateInput& source = rows[source_index];
        if (!base_candidate_accepts(source, playthrough, terrain, descriptor) ||
            !pool_role_accepts(source.role, pool_kind)) {
            continue;
        }
        const int mapped_index = pool_kind == 2
            ? mapped_general_row(
                source_index,
                role_02_ordinal,
                rows,
                replacements,
                replacement_count)
            : static_cast<int>(source_index);
        const float cost = rows[mapped_index].cost;
        if (cost <= remaining && (!prefer_maximum_cost || cost == maximum_cost)) {
            ++count;
        }
    }
    if (count == 0u) {
        return -1;
    }
    std::uint32_t selected = (local_state >> 16u) % count;
    role_02_ordinal = 0u;
    for (std::uint32_t source_index = 0u; source_index < row_count; ++source_index) {
        const EnemyCandidateInput& source = rows[source_index];
        if (!base_candidate_accepts(source, playthrough, terrain, descriptor) ||
            !pool_role_accepts(source.role, pool_kind)) {
            continue;
        }
        const int mapped_index = pool_kind == 2
            ? mapped_general_row(
                source_index,
                role_02_ordinal,
                rows,
                replacements,
                replacement_count)
            : static_cast<int>(source_index);
        const float cost = rows[mapped_index].cost;
        if (cost > remaining || (prefer_maximum_cost && cost != maximum_cost)) {
            continue;
        }
        if (selected == 0u) {
            return mapped_index;
        }
        --selected;
    }
    return -1;
}

__host__ __device__ void run_budget_helper(
    const EnemyCandidateInput* rows,
    std::uint32_t row_count,
    std::uint8_t playthrough,
    const EnemyTerrainInput& terrain,
    const DescriptorState& descriptor,
    int pool_kind,
    float budget,
    std::uint32_t& rng_state,
    bool first_group,
    const std::uint16_t* replacements,
    std::uint32_t replacement_count,
    const std::uint32_t* criterion_keys,
    const std::uint16_t* group_offsets,
    std::uint32_t group_count,
    std::uint32_t& matched_mask) {
    rng_state = lcg_step(rng_state);
    std::uint32_t local_state = static_cast<std::uint16_t>(rng_state >> 16u);
    float remaining = budget;
    if (remaining <= 0.0f) {
        return;
    }
    while (remaining > 0.0f) {
        local_state = lcg_step(local_state);
        const int selected = choose_budget_candidate(
            rows,
            row_count,
            playthrough,
            terrain,
            descriptor,
            pool_kind,
            remaining,
            first_group,
            local_state,
            replacements,
            replacement_count);
        if (selected < 0) {
            return;
        }
        mark_enemy_constraints(
            rows[selected].lookup_key,
            criterion_keys,
            group_offsets,
            group_count,
            matched_mask);
        if (first_group) {
            return;
        }
        remaining = subtract_f32(remaining, rows[selected].cost);
    }
}

__host__ __device__ bool match_enemy_constraints_for_seed(
    std::uint32_t displayed_seed,
    std::uint32_t terrain_row_index,
    std::uint8_t playthrough,
    int mode_threshold,
    const int* descriptor_thresholds,
    int selector_threshold,
    int role_five_threshold,
    std::uint8_t selector_value,
    const EnemyCandidateInput* rows,
    std::uint32_t row_count,
    const EnemyTerrainInput* terrains,
    std::uint32_t terrain_count,
    const EnemyContextInput* contexts,
    std::uint32_t context_count,
    const std::uint32_t* criterion_keys,
    const std::uint16_t* group_offsets,
    std::uint32_t group_count,
    std::uint32_t* observed_mask) {
    if (observed_mask != nullptr) {
        *observed_mask = 0u;
    }
    if (terrain_row_index >= terrain_count) {
        return false;
    }
    const int context_index = choose_context(
        displayed_seed,
        mode_threshold,
        contexts,
        context_count);
    if (context_index < 0) {
        return group_count == 0u;
    }
    const EnemyContextInput& context = contexts[context_index];
    const EnemyTerrainInput& terrain = terrains[terrain_row_index];
    const DescriptorState descriptor = generate_descriptor(
        displayed_seed,
        context.branch_class,
        descriptor_thresholds,
        selector_threshold,
        selector_value);
    const std::uint32_t target_mask = group_count == 32u
        ? 0xFFFFFFFFu
        : ((1u << group_count) - 1u);
    std::uint32_t matched_mask = 0u;
    std::uint32_t rng_state = displayed_seed & 0x0FFFFFFFu;
    const int active_count = active_budget_count(context);

    if (context.branch_class == 0u) {
        bool selected_rows[kMaximumEnemyRows] = {};
        bool blocked_groups[256] = {};
        const int highest = active_count - 1;
        for (int group_index = highest; group_index >= 0; --group_index) {
            bool use_role_five = true;
            bool has_role_five = false;
            for (std::uint32_t index = 0u; index < row_count; ++index) {
                const EnemyCandidateInput& row = rows[index];
                if (!selected_rows[index] && !blocked_groups[row.linked_group] &&
                    row.role == 5u &&
                    base_candidate_accepts(row, playthrough, terrain, descriptor)) {
                    has_role_five = true;
                    break;
                }
            }
            use_role_five = has_role_five;
            if (has_role_five && group_index != highest) {
                rng_state = lcg_step(rng_state);
                use_role_five = roll_10000_from_u16(
                    static_cast<std::uint16_t>(rng_state >> 16u)) >= role_five_threshold;
            }

            rng_state = lcg_step(rng_state);
            std::uint32_t local_state = static_cast<std::uint16_t>(rng_state >> 16u);
            float remaining = context.budgets[group_index];
            bool prefer_maximum = true;
            std::uint16_t group_selected[kMaximumGroupSelections] = {};
            std::uint32_t group_selected_count = 0u;
            while (remaining > 0.0f) {
                float maximum_cost = -1.0f;
                std::uint32_t count = 0u;
                for (std::uint32_t index = 0u; index < row_count; ++index) {
                    const EnemyCandidateInput& row = rows[index];
                    if (selected_rows[index] ||
                        (row.linked_group != 0u && blocked_groups[row.linked_group]) ||
                        row.role != (use_role_five ? 5u : 4u) ||
                        !base_candidate_accepts(row, playthrough, terrain, descriptor) ||
                        row.cost > remaining) {
                        continue;
                    }
                    if (prefer_maximum && row.cost > maximum_cost) {
                        maximum_cost = row.cost;
                    }
                }
                for (std::uint32_t index = 0u; index < row_count; ++index) {
                    const EnemyCandidateInput& row = rows[index];
                    if (selected_rows[index] ||
                        (row.linked_group != 0u && blocked_groups[row.linked_group]) ||
                        row.role != (use_role_five ? 5u : 4u) ||
                        !base_candidate_accepts(row, playthrough, terrain, descriptor) ||
                        row.cost > remaining ||
                        (prefer_maximum && row.cost != maximum_cost)) {
                        continue;
                    }
                    ++count;
                }
                if (count == 0u) {
                    break;
                }
                local_state = lcg_step(local_state);
                std::uint32_t selected_ordinal = (local_state >> 16u) % count;
                int selected = -1;
                for (std::uint32_t index = 0u; index < row_count; ++index) {
                    const EnemyCandidateInput& row = rows[index];
                    if (selected_rows[index] ||
                        (row.linked_group != 0u && blocked_groups[row.linked_group]) ||
                        row.role != (use_role_five ? 5u : 4u) ||
                        !base_candidate_accepts(row, playthrough, terrain, descriptor) ||
                        row.cost > remaining ||
                        (prefer_maximum && row.cost != maximum_cost)) {
                        continue;
                    }
                    if (selected_ordinal == 0u) {
                        selected = static_cast<int>(index);
                        break;
                    }
                    --selected_ordinal;
                }
                if (selected < 0) {
                    break;
                }
                mark_enemy_constraints(
                    rows[selected].lookup_key,
                    criterion_keys,
                    group_offsets,
                    group_count,
                    matched_mask);
                if (group_selected_count < kMaximumGroupSelections) {
                    group_selected[group_selected_count++] =
                        static_cast<std::uint16_t>(selected);
                }
                remaining = subtract_f32(remaining, rows[selected].cost);
                prefer_maximum = false;
            }
            for (std::uint32_t index = 0u; index < group_selected_count; ++index) {
                const std::uint16_t selected = group_selected[index];
                selected_rows[selected] = true;
                const std::uint8_t linked_group = rows[selected].linked_group;
                if (linked_group != 0u) {
                    blocked_groups[linked_group] = true;
                }
            }
        }
        if (observed_mask != nullptr) {
            *observed_mask = matched_mask;
        }
        return matched_mask == target_mask;
    }

    const int first_group_index = context.branch_class == 1u
        ? active_count - 1
        : 0;
    const int last_group_index = context.branch_class == 1u
        ? -1
        : active_count;
    const int group_step = context.branch_class == 1u ? -1 : 1;
    for (int group_index = first_group_index;
         group_index != last_group_index;
         group_index += group_step) {
        float remaining = context.budgets[group_index];
        std::uint16_t replacements[kMaximumReplacementRows] = {};
        std::uint32_t replacement_count = 0u;
        const bool highest_class1 =
            context.branch_class == 1u && group_index == active_count - 1;
        if (!highest_class1 && !descriptor.flag_23) {
            rng_state = lcg_step(rng_state);
            const int first = select_ticket_candidate(
                rows,
                row_count,
                playthrough,
                terrain,
                descriptor,
                3,
                remaining,
                static_cast<std::uint16_t>(rng_state >> 16u));
            if (first >= 0) {
                mark_enemy_constraints(
                    rows[first].lookup_key,
                    criterion_keys,
                    group_offsets,
                    group_count,
                    matched_mask);
                remaining = subtract_f32(remaining, rows[first].cost);
            }
            rng_state = lcg_step(rng_state);
            const int second = select_ticket_candidate(
                rows,
                row_count,
                playthrough,
                terrain,
                descriptor,
                4,
                remaining,
                static_cast<std::uint16_t>(rng_state >> 16u));
            replacement_count = build_replacements(
                second,
                rows,
                row_count,
                playthrough,
                terrain,
                descriptor,
                replacements);
        }
        run_budget_helper(
            rows,
            row_count,
            playthrough,
            terrain,
            descriptor,
            highest_class1 ? 1 : 2,
            remaining,
            rng_state,
            highest_class1,
            replacements,
            replacement_count,
            criterion_keys,
            group_offsets,
            group_count,
            matched_mask);
    }
    if (observed_mask != nullptr) {
        *observed_mask = matched_mask;
    }
    return matched_mask == target_mask;
}

}  // namespace native_enemy_matcher
