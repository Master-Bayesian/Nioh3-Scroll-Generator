// Standalone known-answer driver. Supply the staged DLL directory and receipt path.
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <algorithm>
#include <array>
#include <bit>
#include <chrono>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <stdexcept>
#include <string>
#include <vector>
#include "native_pc3_search_abi.h"

namespace {
using U=uint32_t;
using Words=std::vector<U>;
using Clock=std::chrono::steady_clock;
constexpr U nvidia=0x10de;
constexpr U tail_enemy=0x812345u;

struct Fixture {
    std::array<Words,PC3_SECTION_COUNT> sections;
    U revision=1, rarity=5, flags=3, mask=2, pivot=1;
    Fixture() {
        auto& s=sections;
        s[Pc3Config]={3,1,10000,10000,0,0,10000,0,0,0,7,7,9999,0,0,0};
        s[Pc3PivotWords]={0x1234};
        s[Pc3Grace].resize(65536,190);
        s[Pc3RollTables].resize(65536+2116,0);
        std::fill(s[Pc3RollTables].begin()+65536,s[Pc3RollTables].end(),73);
        s[Pc3Modes]={13,2,0x3f800000,0,0,0,0,0};
        s[Pc3Terrain]={17,0,0,0,36,77};
        for (U i=0; i<550; ++i) {
            const bool tail=i==549;
            add(Pc3Enemies,{tail ? tail_enemy : i,0x3f800000,tail ? 700u : 0u,
                tail ? 0u : PC3_NONE,0,tail ? 8u : 0u,0,0});
            add(Pc3EnemyTraits,{4});
        }
        s[Pc3BlockedKeys]={700};
        add(Pc3Rules,{700,0x3f800000,30,1,0,0,0});
        add(Pc3Rules,{701,0x3f800000,5,1,0,0,0});
        add(Pc3Rules,{702,0x3f800000,6,1,0,0,0});
        effect(101,1,0,11,0,0);
        effect(102,2,2,11,0,0);
        effect(111,1,1,11,0,0);
        effect(112,2,3,11,0,0);
        effect(190,3,0,0,0,0);
        effect(1,4,0,0,0,0);
        for (U i=0; i<5; ++i)
            add(Pc3Categories,{i,1,1,1,1,1,1,1,1,1,1});
    }
    void add(Pc3Section section,std::initializer_list<U> words) {
        sections[section].insert(sections[section].end(),words);
    }
    void effect(U id,U category,U traits,U stage,U reveal,U fill) {
        add(Pc3Effects,{id,40+category,category,0,0,category,0,traits,stage,reveal,fill,0});
    }
    void group(U kind,U id,U roll=0,U qualifier=0,U scope=0) {
        add(Pc3CriteriaGroups,{kind,scope,U(sections[Pc3Alternatives].size()/3),1});
        add(Pc3Alternatives,{id,roll,qualifier});
    }
    Words pack() const {
        Words words={3,0,revision,mask==1 ? 0u : 0xd523u,mask==1 ? 4u : 5u,4,
            rarity,200,mask,mask==1 ? 0u : mask==2 ? 0x10000000u : 0x30000000u,
            pivot,0x9e37,21,flags,0,0};
        words.resize(16+2*PC3_SECTION_COUNT);
        for (U i=0; i<PC3_SECTION_COUNT; ++i) {
            if (sections[i].empty()) continue;
            words[16+2*i]=U(words.size());
            words[17+2*i]=U(sections[i].size()/PC3_SECTION_STRIDES[i]);
            const auto first=words.size();
            words.insert(words.end(),sections[i].begin(),sections[i].end());
            if (i==Pc3Categories && rarity!=4)
                for (size_t j=first+10; j<words.size(); j+=11) words[j]=0;
        }
        words[1]=U(words.size());
        return words;
    }
};

struct Dll {
    HMODULE dll;
    explicit Dll(const std::filesystem::path& path):dll(LoadLibraryW(path.c_str())) {
        if (!dll) throw std::runtime_error("LoadLibraryW failed: "+std::to_string(GetLastError()));
    }
    // Match the worker lifetime: accelerator modules stay loaded until process exit.
    template<typename T> T symbol(const std::string& name) {
        auto result=GetProcAddress(dll,name.c_str());
        if (!result) throw std::runtime_error("missing export "+name);
        return reinterpret_cast<T>(result);
    }
};

struct Tests {
    std::ofstream& receipt;
    bool first=true, success=true;
    void record(const char* backend,const char* name,bool passed,U code=0,
                const Pc3PageInfo* page=nullptr) {
        if (!first) receipt << ",\n";
        first=false;
        success=success && passed;
        receipt << "    {\"backend\":\"" << backend << "\",\"case\":\"" << name
                << "\",\"pass\":" << (passed?"true":"false") << ",\"status\":" << code;
        if (page) receipt << ",\"hits\":" << page->total_hits << ",\"trials\":" << page->scanned_trials
            << ",\"natural\":" << page->natural_count << ",\"cheap\":" << page->grace_attempt_terrain_count
            << ",\"effects\":" << page->effect_count << ",\"enemy_rule\":" << page->enemy_rule_count
            << ",\"occurrence\":" << page->occurrence_count << ",\"fault\":" << page->fault_flat_plus_one
            << ",\"native_stage\":" << page->native_stage << ",\"native_code\":" << page->native_code;
        receipt << '}';
        std::cout << backend << ' ' << name << ' ' << (passed?"PASS":"FAIL") << " (" << code << ")\n";
    }
};

void legacy(Dll& dll,Tests& t,bool dc) {
    const char* backend=dc?"directcompute":"cuda";
    using V=int (*)();
    if (dc) {
        for (auto name : {"d3d11_effect_acceleration_available","d3d11_effect_adapter_info",
             "collect_effect_preimage_matches_d3d11","match_effect_constraints_d3d11",
             "d3d11_seed_search_abi_version","d3d11_seed_search_available","execute_seed_search_d3d11"})
            dll.symbol<FARPROC>(name);
        using Probe=int (*)(U);
        int abi=dll.symbol<V>("d3d11_seed_search_abi_version")();
        const bool ok=dll.symbol<Probe>("d3d11_seed_search_available")(nvidia)==1 &&
            dll.symbol<Probe>("d3d11_effect_acceleration_available")(nvidia)==1;
        t.record(backend,"legacy_exports_and_seed_preimage_probe",abi==1 && ok,abi);
        using Exec=uint64_t (*)(const U*,U,uint64_t,uint64_t,U,U*,uint64_t*,U,U,U*,int32_t*);
        U words[49]={};
        words[1]=48; words[2]=1; words[3]=0x9e37; words[4]=1; words[48]=0x1234;
        U result[2]={},vendor=0;
        int32_t error=-1;
        auto count=dll.symbol<Exec>("execute_seed_search_d3d11")(words,49,2,3,1,result,nullptr,0,nvidia,&vendor,&error);
        t.record(backend,"legacy_natural_dispatch",count==1 && result[0]==128600353u &&
            result[1]==2 && vendor==nvidia && error==0,U(error));
        using Preimage=uint64_t (*)(const uint16_t*,U,uint64_t,uint64_t,U,U,U,U,U,U,U,U,U,
            const void*,U,U,U*,uint64_t*,U,U*);
        const uint16_t pivot=0x1234;
        const U path[28]={PC3_NONE};
        constexpr U flat=(2u*0x9e37u)&65535u;
        uint64_t trial=0;
        vendor=0;
        count=dll.symbol<Preimage>("collect_effect_preimage_matches_d3d11")(
            &pivot,1,flat,flat+1,1,1,0xa5e2a705u,1,0,2,5,6,8,path,1,nvidia,&result[0],&trial,1,&vendor);
        t.record(backend,"legacy_preimage_dispatch",count==1 && result[0]==128600353u &&
            trial==flat && vendor==nvidia,U(count));
    } else {
        for (auto name : {"cuda_seed_acceleration_available","seed_accelerator_abi_version",
             "seed_accelerator_build_id","seed_accelerator_set_execution_policy",
             "seed_accelerator_test_force_cuda_failure","seed_accelerator_reset_bulk_cpu_call_count",
             "seed_accelerator_bulk_cpu_call_count","seed_accelerator_last_backend",
             "seed_accelerator_last_cuda_error","seed_accelerator_last_cuda_stage",
             "build_weighted_effect_lookup","generate_ng3_primary_effect_ids",
             "generate_ng3_primary_effect_ids_context","generate_ng3_r4_primary_effect_ids_multi",
             "collect_ng3_r4_primary_pivot_seeds","generate_terrain_row_indices",
             "match_enemy_constraints","match_special_rule_constraints",
             "collect_auxiliary_pivot_matches","collect_natural_pivot_seeds"})
            dll.symbol<FARPROC>(name);
        using Build=const char* (*)();
        using Collect=uint64_t (*)(const uint16_t*,U,uint64_t,uint64_t,uint16_t,U,U*,uint64_t*,uint64_t);
        U seed=0; uint64_t index=0; const uint16_t value=0x1234;
        int abi=dll.symbol<V>("seed_accelerator_abi_version")();
        auto build=dll.symbol<Build>("seed_accelerator_build_id")();
        const bool probe=dll.symbol<V>("cuda_seed_acceleration_available")()==1;
        auto count=dll.symbol<Collect>("collect_natural_pivot_seeds")(&value,1,2,3,0x9e37,1,&seed,&index,1);
        t.record(backend,"legacy_exports_build_id_and_natural_probe",abi==2 && build &&
            std::string(build).size()==71 && probe && count==1 && seed==128600353u &&
            dll.symbol<V>("seed_accelerator_last_backend")()==1,abi);
    }
}

void run(Dll& dll,Tests& t,bool dc,const std::filesystem::path& staging) {
    const char* backend=dc?"directcompute":"cuda";
    legacy(dll,t,dc);
    auto symbol=[dc](const char* base) { return std::string("pc3_seed_search_")+base+(dc?"_d3d11":""); };
    auto version=dll.symbol<Pc3VersionFn>(symbol("abi_version"));
    auto probe=dll.symbol<Pc3ProbeFn>(symbol("probe"));
    auto collect=dll.symbol<Pc3CollectFn>(symbol("collect"));
    auto filter=dll.symbol<Pc3FilterFn>(symbol("filter"));
    Pc3Caps caps{sizeof(Pc3Caps)};
    U status=probe(nvidia,&caps);
    t.record(backend,"abi3_probe_both_ticket_revisions",status==Pc3Ok && version()==3 &&
        caps.backend==(dc?2u:1u) && caps.revision_bits==3 && caps.feature_bits==(15 | PC3_FEATURE_CALAMITY_PATH_REVEAL) &&
        caps.max_enemy_rows==4096 && caps.max_rule_rows==1024,status);
    if (status!=Pc3Ok) return;

    auto check=[&](const char* name,const Fixture& fixture,Words seeds,Words expected) {
        auto words=fixture.pack();
        Words outcome(seeds.size(),99);
        Pc3PageInfo page{sizeof(Pc3PageInfo)};
        U code=filter(words.data(),U(words.size()),nvidia,seeds.data(),U(seeds.size()),outcome.data(),&page);
        if (outcome!=expected) {
            std::cout << "  outcomes:";
            for (U n:outcome) std::cout << ' ' << n;
            std::cout << '\n';
        }
        t.record(backend,name,code==Pc3Ok && outcome==expected,code,&page);
    };

    Fixture r5;
    r5.group(1,190);
    r5.group(2,111,73);
    r5.group(3,102,73);
    r5.group(4,77);
    r5.group(5,0);
    r5.group(6,701);
    r5.group(7,123); // Raw requirement is overridden by the occurrence group.
    r5.group(8,7);
    r5.group(9,111,73,0,1);
    r5.group(9,102,73,0,2);
    r5.group(10,tail_enemy,0,0x101);
    r5.group(11,102,73);
    check("r5_rev1_mask2_star_rule_solo_550",r5,{1,2,0,0x10000001},{1,0,0,0});
    r5.revision=2;
    r5.mask=4;
    r5.sections[Pc3Alternatives][5*3]=702;
    check("r5_rev2_mask4_two_word_ticket_solo_550",r5,{1,2},{1,0});
    if (!dc) {
        const auto words=r5.pack();
        std::ofstream fixture(staging/"PC3_ABI3_GOLDEN_PLAN.bin",std::ios::binary);
        fixture.write(reinterpret_cast<const char*>(words.data()),words.size()*sizeof(U));
    }

    for (const auto [count, dense] : std::array<std::pair<U,U>,5>{
            {{487,31}, {512,32}, {513,63}, {550,64}, {4096,64}}}) {
        Fixture wide=r5;
        wide.sections[Pc3Enemies].clear();
        wide.sections[Pc3EnemyTraits].assign(count,4);
        wide.sections[Pc3BlockedKeys].clear();
        for (U i=0; i<dense; ++i) {
            wide.add(Pc3BlockedKeys,{700-dense+i});
            wide.add(Pc3Rules,{700-dense+i,0,0,0,0,0,0});
        }
        wide.add(Pc3BlockedKeys,{700});
        for (U i=0; i+1<count; ++i) {
            const U key=i<dense ? 700-dense+i : 0;
            wide.add(Pc3Enemies,{i,0x3f800000,key,i<dense ? i : PC3_NONE,0,0,0,0});
        }
        wide.add(Pc3Enemies,{tail_enemy,0x3f800000,700,dense,0,8,0,0});
        const auto name="roster_tail_"+std::to_string(count)+"_blocked_bit_"+std::to_string(dense);
        check(name.c_str(),wide,{1,2},{1,0});
    }

    Fixture invalid_certificate;
    invalid_certificate.flags |= PC3_PLAN_FLAG_TOTAL_AUXILIARY;
    invalid_certificate.sections[Pc3Enemies][1]=0x30800000u;
    const auto invalid_words=invalid_certificate.pack();
    U input=1, outcome=99;
    Pc3PageInfo invalid_info{sizeof(Pc3PageInfo)};
    const U invalid_status=filter(invalid_words.data(),U(invalid_words.size()),nvidia,&input,1,&outcome,&invalid_info);
    t.record(backend,"invalid_auxiliary_budget_certificate",invalid_status==Pc3Invalid &&
        invalid_info.native_stage==Pc3Validate,invalid_status,&invalid_info);

    Fixture fallback;
    fallback.sections[Pc3Effects][2*12+8]=0;
    fallback.sections[Pc3Effects][3*12+8]=0;
    check("star_filter_rejects_empty_bonus_fallback",fallback,{1,2},{0,0});
    fallback.flags=1;
    check("empty_bonus_retries_ordinary",fallback,{1,2},{1,1});
    fallback.flags=3;
    fallback.rarity=3;
    check("r3_placeholder_is_not_a_star",fallback,{1},{0});

    Fixture r4;
    r4.rarity=4;
    r4.sections[Pc3Config][1]=0;
    // Slot two is a Calamity Path. A starred special row is eligible only
    // during reveal in this fixture, exercising both independent filters.
    r4.effect(114,4,3,0,5,0);
    r4.effect(113,0,1,0,0,5);
    r4.group(2,101,73);
    r4.group(3,114,73);
    check("r4_calamity_path_replacement_star",r4,{1,2},{1,1});
    r4.sections[Pc3CriteriaGroups].clear();
    r4.sections[Pc3Alternatives].clear();
    r4.sections[Pc3Effects][1*12+8]=0;
    r4.sections[Pc3Effects][5*12+7]=2;
    r4.sections[Pc3Effects][5*12+8]=11;
    r4.group(9,113,73,0,2);
    check("r4_temporary_r5_fill",r4,{1},{1});

    Fixture branch0;
    branch0.sections[Pc3Config][3]=0;
    branch0.sections[Pc3Config][12]=5000;
    branch0.sections[Pc3Modes]={7,0,0x3f800000,0x3f800000,0,0,0,0};
    branch0.sections[Pc3Enemies].clear();
    branch0.sections[Pc3EnemyTraits]={4,4,4};
    branch0.sections[Pc3BlockedKeys].clear();
    branch0.add(Pc3Enemies,{800,0x3f800000,0,PC3_NONE,0,8,0x50001,0});
    branch0.add(Pc3Enemies,{801,0x3f800000,0,PC3_NONE,0,8,0x50001,0});
    branch0.add(Pc3Enemies,{802,0x3f400000,0,PC3_NONE,0,8,0x50002,0});
    branch0.add(Pc3Positions,{17,0x101,1,0});
    branch0.add(Pc3Positions,{17,0x101,1,0});
    branch0.group(10,801,0,0x101);
    branch0.group(10,802);
    check("branch0_sibling_removal_reverse_position_wraith",branch0,{1},{1});
    branch0.sections[Pc3EnemyTraits][2]=0;
    // The first displayed enemy is gated. The next uses the first ticket
    // (8898), which exceeds 5000. The second ticket (3870) would accept it.
    check("wraith_gate_preserves_first_ticket",branch0,{1},{0});
    branch0.sections[Pc3EnemyTraits][2]=4;
    branch0.sections[Pc3Alternatives][0]=800;
    check("branch0_removed_sibling_unavailable",branch0,{1},{0});
    branch0.sections[Pc3Modes][1]=1;
    branch0.sections[Pc3Modes][3]=0;
    branch0.sections[Pc3Config][12]=9999;
    branch0.sections[Pc3Alternatives][0]=801;
    branch0.sections[Pc3CriteriaGroups].resize(4);
    // Seed 5 enters branch 1. Its first local word, from parent word 5, is 5.
    check("branch1_highest_five_pool",branch0,{5},{1});

    Fixture common;
    common.sections[Pc3Config][6]=0;
    common.sections[Pc3Modes][2]=0x40000000; // Budget 2, special consumes 1.
    common.sections[Pc3Enemies].clear();
    common.sections[Pc3BlockedKeys].clear();
    common.sections[Pc3EnemyTraits]={4,4,4,4};
    common.add(Pc3Enemies,{810,0x3f800000,0,PC3_NONE,0,8,1,0});
    common.add(Pc3Enemies,{811,0x3f800000,0,PC3_NONE,0,8,1,0});
    common.add(Pc3Enemies,{812,0x3f800000,0,PC3_NONE,0,8,0x20002,0});
    common.add(Pc3Enemies,{813,0x3f800000,0,PC3_NONE,0,8,0x10000,0});
    common.group(7,810);
    common.group(7,813);
    check("branch2_ordered_common_substitution",common,{6},{1});
    common.sections[Pc3Alternatives][0]=812;
    check("branch2_common_replaces_original_row",common,{6},{0});

    Fixture ordinary;
    ordinary.mask=1;
    ordinary.flags=2;
    ordinary.sections[Pc3Grace].clear();
    ordinary.sections[Pc3Config][0]=2;
    // Only stage effect 111 can fill the bonus request. The normal request
    // must come from a different category for either promotion arrangement.
    ordinary.sections[Pc3Effects][1*12+7]=0;
    ordinary.sections[Pc3Effects][3*12+8]=0;
    check("ordinary_assembly_no_grace",ordinary,{1,2,6},{1,0,1});

    Fixture overflow;
    auto words=overflow.pack();
    Pc3Window w{sizeof(Pc3Window),nvidia,0,64,1,0};
    Pc3Hit hit{0,0};
    Pc3PageInfo page{sizeof(Pc3PageInfo)};
    U code=collect(words.data(),U(words.size()),&w,&hit,&page);
    t.record(backend,"capacity_one_exact_overflow",code==Pc3Overflow &&
        page.total_hits==6 && page.scanned_trials==64 && page.natural_count==6,code,&page);
    w.stop_flat=3;
    page.struct_bytes=sizeof(Pc3PageInfo);
    code=collect(words.data(),U(words.size()),&w,&hit,&page);
    t.record(backend,"capacity_one_exact_write",code==Pc3Ok && page.total_hits==1 &&
        hit.display_seed==128600353 && hit.local_offset==2,code,&page);
    w.output_capacity=0;
    code=collect(words.data(),U(words.size()),&w,nullptr,&page);
    t.record(backend,"capacity_zero_count",code==Pc3Overflow && page.total_hits==1,code,&page);

    Fixture fixed;
    fixed.pivot=2;
    fixed.sections[Pc3PivotWords]={0x1234,0x1235};
    fixed.sections[Pc3PivotFamilies]={0,1,1,1,0,1,0,0, 1,1,1,1,1,1,0,0};
    fixed.sections[Pc3PromotionRanges]={0x12341234,0x12351235};
    words=fixed.pack();
    w.start_flat=65520; w.stop_flat=65554; w.output_capacity=4;
    std::array<Pc3Hit,4> hits{};
    code=collect(words.data(),U(words.size()),&w,hits.data(),&page);
    std::sort(hits.begin(),hits.begin()+3,[](Pc3Hit a,Pc3Hit b){ return a.local_offset<b.local_offset; });
    t.record(backend,"fixed_family_seam_and_local_offsets",code==Pc3Ok && page.total_hits==3 &&
        hits[0].local_offset==11 && hits[0].display_seed==179901922 &&
        hits[1].local_offset==28 && hits[1].display_seed==247868727 &&
        hits[2].local_offset==31 && hits[2].display_seed==7217734,code,&page);

    Fixture terminal;
    terminal.sections[Pc3PivotWords].resize(65536);
    for (U i=0; i<65536; ++i) terminal.sections[Pc3PivotWords][i]=i;
    words=terminal.pack();
    words[11]=1;
    w.start_flat=0xffffffffull; w.stop_flat=0x100000000ull; w.output_capacity=1;
    code=collect(words.data(),U(words.size()),&w,&hit,&page);
    t.record(backend,"natural_terminal_flat",code==Pc3Ok && page.scanned_trials==1 &&
        page.total_hits==1 && hit.local_offset==0 && hit.display_seed==221622774,code,&page);

    w.output_capacity=0;
    words[13]|=16;
    code=collect(words.data(),U(words.size()),&w,nullptr,&page);
    t.record(backend,"invalid_reserved_query_flag",code==Pc3Invalid && page.native_stage==Pc3Validate,code,&page);
    Fixture fault;
    fault.sections[Pc3Effects][1*12+8]=0;
    fault.sections[Pc3Effects][3*12+8]=0;
    words=fault.pack();
    w.start_flat=2; w.stop_flat=64;
    code=collect(words.data(),U(words.size()),&w,nullptr,&page);
    t.record(backend,"earliest_evaluation_fault",code==Pc3EvaluationFault &&
        page.fault_flat_plus_one==3,code,&page);
}
} // namespace

int wmain(int argc,wchar_t** argv) {
    if (argc!=3) return 2;
    const std::filesystem::path staging=argv[1];
    std::ofstream receipt{std::filesystem::path(argv[2])};
    if (!receipt) return 2;
    receipt << "{\n  \"schema\":\"nioh3-pc3-native-selftest/v1\",\n  \"cases\":[\n";
    Tests tests{receipt};
    const auto start=Clock::now();
    for (bool dc : {false,true}) {
        try {
            Dll dll(staging/(dc?L"nioh3_effect_preimage_accelerator.dll":L"nioh3_seed_accelerator.dll"));
            run(dll,tests,dc,staging);
        } catch (const std::exception& error) {
            std::cerr << error.what() << '\n';
            tests.record(dc?"directcompute":"cuda","load_or_export_exception",false);
        }
    }
    const auto elapsed=std::chrono::duration_cast<std::chrono::milliseconds>(Clock::now()-start).count();
    const bool pass=tests.success && elapsed<5000;
    receipt << "\n  ],\n  \"elapsed_ms\":" << elapsed << ",\n  \"pass\":" << (pass?"true":"false") << "\n}\n";
    receipt.close();
    std::cout.flush();
    std::cerr.flush();
    return pass ? 0 : 1;
}
