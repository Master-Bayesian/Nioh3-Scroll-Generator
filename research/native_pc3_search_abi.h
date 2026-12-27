#pragma once
#include <stddef.h>
#include <stdint.h>

#define PC3_SEED_SEARCH_ABI 3u
#define PC3_SECTION_COUNT 21u
#define PC3_FEATURE_CALAMITY_PATH_REVEAL (1u << 4)
#define PC3_FEATURE_FULL_PROJECTION (1u << 5)
#define PC3_DISPLAY_MASK 0x0fffffffu
#define PC3_CALAMITY 0xd523u
#define PC3_NONE 0xffffffffu
#define PC3_MAX_ENEMY_ROWS 4096u
#define PC3_MAX_RULE_ROWS 1024u
#define PC3_MAX_MODE_ROWS 32u
#define PC3_MAX_TERRAIN_ROWS 256u
#define PC3_MAX_EFFECT_ROWS 65536u
#define PC3_MAX_SLOTS 7u
#define PC3_MAX_PLAN_WORDS 4194304u
#define PC3_MAX_WINDOW_TRIALS 1048576u

enum Pc3Status : uint32_t {
    Pc3Ok, Pc3Overflow, Pc3Invalid, Pc3Unsupported, Pc3DeviceFailure, Pc3EvaluationFault
};
enum Pc3NativeStage : uint32_t {
    Pc3NoStage, Pc3Validate, Pc3Upload, Pc3Dispatch, Pc3Readback
};
enum Pc3PlanFlags : uint32_t {
    PC3_PLAN_FLAG_HAS_GRACE = 1u,
    PC3_QUERY_FLAG_REQUIRE_STAR_EFFECT = 2u,
    PC3_PLAN_FLAG_TOTAL_AUXILIARY = 4u,
    PC3_PLAN_FLAG_R4_PRIMARY_PIVOT = 8u,
    PC3_PLAN_FLAG_FIRST_CLEAR_REVEAL = 16u,
    PC3_PLAN_FLAG_R5_REVISION = 32u,
    PC3_PLAN_FLAG_MASTERPIECE_CHECK = 64u,
    PC3_PLAN_FLAG_MASTERPIECE_UPGRADE = 128u,
};
enum Pc3Revision : uint32_t { Pc3Revision1 = 1, Pc3Revision2 = 2 };
enum Pc3Pivot : uint32_t { Pc3NaturalPivot = 1, Pc3FixedDrawPivot = 2 };
enum Pc3Criteria : uint32_t {
    Pc3CriterionGrace = 1, Pc3CriterionPrimary, Pc3CriterionSecondary,
    Pc3CriterionTerrainKey, Pc3CriterionTerrainRow, Pc3CriterionRuleKey,
    Pc3CriterionEnemyKey, Pc3CriterionAttempts, Pc3CriterionEffectOccurrence,
    Pc3CriterionEnemyOccurrence, Pc3CriterionGroupedRoll
};
// Section descriptors follow Pc3SearchPlanHeader. Offsets are absolute words;
// references inside rows are zero-based section-local indices.
enum Pc3Section : uint32_t {
    Pc3Config, Pc3PivotWords, Pc3PivotFamilies, Pc3PromotionRanges, Pc3Grace,
    Pc3PrimaryLookups, Pc3Effects, Pc3Categories, Pc3RollTables, Pc3Modes,
    Pc3Terrain, Pc3Enemies, Pc3EnemyTraits, Pc3Rules, Pc3BlockedKeys, Pc3Positions,
    Pc3CriteriaGroups, Pc3Alternatives, Pc3FillWeights, Pc3RevealWeights, Pc3FillCategories
};
//
// Config: stage count, promotion count/cut, mode cut, three descriptor cuts,
// selector cut, five-pool cut, selector, attempt min/max, Wraith cut,
// stage/fill roll matrices, reserved.
// Pivot families: bucket start/count, pivot draw, promotion draw, range
// start/count, reserved[2]. Each range stores low u16, then high u16.
// Effects: id, group, raw category, two conflict words, metadata category,
// metadata flags, star/special bits, stage/reveal/fill weights, reserved.
// Categories: key, current capacity, allocator cap, seven allocator weights,
// temporary R5 capacity. Roll tables start with the dense 46-index lookup.
// Modes: id, branch, five float budgets, alternate-weight bit.
// Terrain: id, marker, flags, class, two optional display keys.
// Enemies: lookup, float cost, blocked key/index, terrain exclusions,
// difficulty bits, sibling/selector/role/terrain-class bytes, reserved.
// Enemy traits: database present, kind 0/3, Wraith gate.
// Rules: key, float cost, weight, raw flags, two groups, active group bits.
// Positions: terrain ID, slot mask, sync, flags.
// Criterion groups: kind, scope, alternative start/count.
// Alternatives: id/key, minimum roll, qualifier state/availability bytes.
// The last three sections hold row-aligned alternate fill/reveal weights and
// temporary R5 metadata categories.
inline constexpr uint32_t PC3_SECTION_STRIDES[PC3_SECTION_COUNT] = {
    16, 1, 8, 1, 1, 1, 12, 11, 1, 8, 6, 8, 1, 7, 1, 4, 4, 3, 1, 1, 1
};

struct Pc3SearchPlanHeader {
    uint32_t abi_version, plan_words, revision, record_type, ui_category, difficulty;
    uint32_t rarity, level, mode_mask, assembly_flags, pivot_kind, low16_stride;
    uint32_t section_count, flags, reserved0, reserved1;
};
struct Pc3SectionDescriptor { uint32_t word_offset, row_count; };
struct Pc3Window {
    uint32_t struct_bytes, preferred_vendor;
    uint64_t start_flat, stop_flat;
    uint32_t output_capacity, reserved;
};
struct Pc3Hit { uint32_t display_seed, local_offset; };
struct Pc3PageInfo {
    uint32_t struct_bytes, backend, native_stage, native_code;
    uint64_t total_hits, scanned_trials, natural_count, grace_attempt_terrain_count;
    uint64_t effect_count, enemy_rule_count, occurrence_count, fault_flat_plus_one;
};
struct Pc3Caps {
    uint32_t struct_bytes, backend, revision_bits, feature_bits;
    uint32_t max_enemy_rows, max_rule_rows, max_window_trials, reserved;
};
static_assert(sizeof(Pc3SearchPlanHeader) == 64 && offsetof(Pc3SearchPlanHeader, flags) == 52);
static_assert(sizeof(Pc3SectionDescriptor) == 8);
static_assert(sizeof(Pc3Window) == 32 && offsetof(Pc3Window, start_flat) == 8);
static_assert(sizeof(Pc3Hit) == 8);
static_assert(sizeof(Pc3PageInfo) == 80 && offsetof(Pc3PageInfo, fault_flat_plus_one) == 72);
static_assert(sizeof(Pc3Caps) == 32);

using Pc3VersionFn = uint32_t (*)();
using Pc3ProbeFn = uint32_t (*)(uint32_t, Pc3Caps*);
using Pc3CollectFn = uint32_t (*)(const uint32_t*, uint32_t, const Pc3Window*, Pc3Hit*, Pc3PageInfo*);
using Pc3FilterFn = uint32_t (*)(const uint32_t*, uint32_t, uint32_t, const uint32_t*, uint32_t,
                                 uint32_t*, Pc3PageInfo*);
