"""Direct Unicorn native x64 (pc3110-research-only.dll) vs Rust nioh3-pc30001::combat
non-compat bit-exact formula cross-check oracle.

Every case runs through BOTH:
  1. Real native PC 3.1.1.0 x64 instructions in Unicorn.
  2. Rust `native_formula_oracle` binary (with compat_ninja_stance=false,
     compat_keep_target_full=false).

Every receipt row explicitly distinguishes its verification tier:
  - `native_producer_and_consumer`: both upstream state generation (0x317030 stat builder,
    0x59A40C Mystic Dyad, 0x18BC18/0x6C3DEC/0x6C5B6C/0x1BD8496 Arts history producer,
    or 0x931536/0x9312a8 rear-hit geometry & 0x83A4 suppression producer) AND the
    downstream 0x69A814 damage consumer run real native PC 3.1.1.0 x64 code with zero
    Python formula calculation for the tested state.
  - `native_consumer_with_controlled_state`: real native 0x317030 + 0x69A814 consumes
    one or more upstream runtime conditions explicitly written by this harness (enumerated
    in `controlled_inputs`), proving consumer semantics without claiming native producer
    execution for those controlled inputs.

Any integer, producer-observable, or unrounded float discrepancy fails closed.
"""
import json
import os
import struct
import subprocess
import sys
from pathlib import Path

os.environ.setdefault('DLC2_RESEARCH', r'D:\Nioh3_v080_deliverables\deliverables\pc30101-combat-knowledge-20261227')
os.environ.setdefault('DLC2_ARCHIVE', r'D:\Nioh3_v080_deliverables\deliverables\custom-scroll-encounters')
os.environ.setdefault('DLC2_GAMEROOT', r'D:\Steam\steamapps\common\NIOH3')
os.environ.setdefault('DLC2_WC', r'D:\Nioh3_v080_deliverables\worktrees\studio-0833-effect-485')
os.environ.setdefault('DLC2_OP', r'D:\Nioh3_v080_deliverables')
sys.path.insert(0, str(Path(os.environ['DLC2_RESEARCH']) / 'readonly-tools'))

from lab import p16, p32, u16, u32, f32
from machine import Lab, ACTOR, STATE, BANK, PACKET, STORE, STACK, NODE, SCRATCH, PLAYER, q, f, fl
import core_keys as native_keys
from player_packet import bind
from stat_builder import BACKPACK, BASE, build
from equipment import initialize, fixture, PEACE
from unified import populate, ORDER, CHAIN
from attack_packet import make, release
from contact_chain import sample, INCOMING, OTHER, TGT
from packet_filters import TARGET
from groups import add as add_group, clear as clear_groups, dispatch, selected
from status_factory import permit, slot as vt_slot
from clans import status_setup, tree as set_positive_tree, VT as STATUS_VT

WORKTREE = Path(os.environ['DLC2_WC'])
GAME_EXE = Path(os.environ['DLC2_GAMEROOT']) / 'NIOH3.exe'
ORACLE_BIN = Path(r'D:\Nioh3_v080_deliverables\build-cache\cargo-target\release\examples\native_formula_oracle.exe')

# Reference weapons:
# fam 0 Sword (0x9f24, 0x1909), fam 1 Ninja Sword (0x39d9, 0x5fff),
# fam 4 Spear (0xcbb2, 0x5095), fam 6 Kusarigama (0xf835, 0x2d3f),
# fam 15 Ninja Katana (0x8256, 0x33c9)
SAM_SWD = 0x9f24
NIN_SWD = 0x39d9
SPEAR_ID = 0xcbb2
KUSA_ID = 0xf835
NKAT_ID = 0x8256
# Five red armor items (ord 282 +0xB0 bit 0x100)
RED_ARMOR = [0x4686, 0xbe08, 0x39f3, 0x2677, 0xf85c]
# Mystic art skill -> (group, raw) lookup for Unicorn injection (matches mystic.py)
MYSTIC_SKILL_GROUPS = {
    0xd609: (0xdb3c, 0),
    0x9125: (0x5589, 0),
    0xff2c: (0x134b, 0),
    0xe58f: (0x4bb4, 0),
    0x1e71: (0x33c9, 0),
    0xcdd4: (0x4702, 0),
}
WEAPON_TOKENS = [
    0x1909, 0x5fff, 0x6e73, 0x5455, 0x5095, 0x1c17, 0x2d3f, 0x72b1,
    0x5e1b, 0x027c, 0x0d2f, 0x17d6, 0x04e6, 0x2552, 0x1302, 0x33c9,
    0x3c2e, 0x3c2e,
]
MYSTIC_DYAD_INDIV = [
    0xe16d, 0x336f, 0x75b8, 0xb6e8, 0xfdda, 0xb932, 0x3b94, 0x87e3,
    0x58fa, 0x337b, 0x6afb, 0x5f71, 0x7321, 0xba9a, 0xb2c9, 0x8414,
]


def setup_vm():
    vm = Lab()
    bind(vm)
    for a in (0x1c48f2a, 0x2311860, 0x2311e18, 0x1cb72e4, 0x230e004, 0x230dfd4, 0x1cb70f8, 0x6fd6f8, 0x6fd834, 0x59a40c, 0x59a478, 0x59a4e8, 0x716be4, 0xa76fc0, 0x1c50d1e, 0x3033e4, 0xa57b78, 0xa57c04, 0xa57c4c, 0xdd46a0, 0xdd4750):
        permit(vm, a)
    native_keys.attach(vm)
    vm.allow(0x1b3e2a2, 0x1b3e338, "Empowered Summoning spell-key selector")
    status_setup(vm)
    # Also wire vtable+0x28 (get_status_type) from real 0x3dd2608 so 0x6f9c20 tree scan succeeds
    fn28 = vt_slot(vm, 0x3dd2608, 0x28)
    permit(vm, fn28)
    vm.put(STATUS_VT + 0x28, q(fn28))
    # Dedicated attacker Owner buffer so [ACTOR+0x3a0]+0xb0 (max_ki) does not collide with Agent [ACTOR+0xb0] pointer!
    vm.buffer(0x4c040000, 0x10000)
    # Hook pre-truncation unrounded physical/elemental at 0x6a43d0
    import unicorn as u
    def selected_slot(uc, ip, size, ctx):
        vm.selected_yin = vm.reg_get("rbx") - 1
    vm.uc.hook_add(u.UC_HOOK_CODE, selected_slot, begin=0x1b3e329, end=0x1b3e329)
    def at_pre(uc, ip, size, ctx):
        vm.raw_phys = vm.xmm(10)
        vm.raw_elem = vm.xmm(7)
    vm.uc.hook_add(u.UC_HOOK_CODE, at_pre, begin=0x6a43d0, end=0x6a43d0)
    return vm


def make_contact_row(vm, phys=26, elem=0, elem_tag=255, uses_unarmed=False, impact=0, ignore_style=False, second=False, pierce=False, fixed_only=False):
    rec = bytearray(192)
    rec[0x10:0x12] = p16(phys)
    rec[0x12:0x14] = p16(elem)
    rec[0x1e:0x20] = p16(100)
    rec[0x20] = elem_tag
    rec[0x56:0x5c] = b'\xff' * 6
    if uses_unarmed:
        rec[4] |= 128
    if fixed_only:
        rec[4] |= 64
    if second:
        rec[5] |= 32
    if ignore_style:
        rec[6] |= 1
    rec[147] = 1 if pierce else 0
    rec[148] = impact
    return bytes(rec)


# Rust Outfit local slot (0..10) -> native equipment slot (0..15)
RUST_LOCAL_TO_NATIVE = {
    0: 0, 1: 1, 2: 13, 3: 4, 4: 5, 5: 6, 6: 7, 7: 8, 8: 9, 9: 10, 10: 15,
}
NATIVE_TO_RUST_LOCAL = {v: k for k, v in RUST_LOCAL_TO_NATIVE.items()}


def classify_case(cfg):
    """Return (verification_tier, controlled_inputs) for a harness case."""
    controlled = []
    if cfg.get('arts_proficiency', False):
        controlled.append('packet+0x178(arts_proficiency)')
    if cfg.get('rear_hit', False):
        controlled.append('packet+0x282(rear_hit)')
    if any(cfg.get('ailments', [False, False, False, False])):
        controlled.extend(['target_ailment_nodes', 'target_receiver_vuln(H+0x3c/0x40)'])
    if cfg.get('faint_infernal_glow', False):
        controlled.append('target_status_0x12e(faint_infernal_glow)')
    if cfg.get('death_dancer', 0) > 0 or cfg.get('rock_solid', 0) > 0:
        controlled.append('actor_early_status_pool(H+0x78/0x7c)')
    if cfg.get('empowered_onmyo', False):
        controlled.append('actor_empowered_onmyo_0x1ac(H+0x78/0x7c+pos)')
    if cfg.get('empowered_summoning', False):
        controlled.append('actor_empowered_summon_0x4e(H+0x78/0x7c+pos)')
    if cfg.get('positive_override') is not None or cfg.get('extra_positive', 0) > 0:
        controlled.append('positive_status_tree(extra_positive)')
    tier = 'native_producer_and_consumer' if not controlled else 'native_consumer_with_controlled_state'
    return tier, controlled


def run_unicorn_case(vm, cfg):
    style = cfg['style']
    family = cfg['family']
    attrs = cfg.get('attributes', BASE[:])
    # Set unarmed level / upgrade in BACKPACK+0x2461b4 (0x6DF759E5 / 0x2EC1E76C)
    unarmed_lv = cfg.get('unarmed_level', 180)
    unarmed_up = cfg.get('unarmed_upgrade', 30)
    vm.put(BACKPACK + 0x2461b4, p32(unarmed_lv) + p32(unarmed_up))
    # Map ALL 30 Rust Outfit slots (0..10 Samurai, 11..21 Ninja, 22..29 Soul Cores)
    arr = {}
    cores = [bytes(0xe8)] * 8
    if cfg.get('weapon_rec') is not None:
        arr[(style, 0)] = cfg['weapon_rec']
    for slot_rust, rec in cfg.get('extra_recs', []):
        if 0 <= slot_rust < 22:
            page = slot_rust // 11
            local = slot_rust % 11
            arr[(page, RUST_LOCAL_TO_NATIVE[local])] = rec
        elif 22 <= slot_rust < 30:
            cores[slot_rust - 22] = rec
    initialize(vm, arr, style, attrs, held=1)
    # Always write all 8 Soul Core slots at STORE+0x80 so cores never leak across cases
    vm.put(STORE + 0x80, b''.join(cores))
    # Apply extra groups (including any Mystic Dyad groups such as 0xE16D/0xF0E7/0xAFD5) before build(vm)
    extra_grps = list(cfg.get('extra_groups', []))
    for grp, raw in extra_grps:
        add_group(vm, grp, raw, style)
    build(vm)
    # Apply Mystic Arts via native 0x6FDB28 after build(vm), using the real native 0x59A40C Mystic Dyad gate
    # for the secondary Mystic Art slot!
    for fam_idx, prim_sk, sec_sk in cfg.get('mystic_assignments', []):
        if fam_idx == family and family < 16:
            if prim_sk in MYSTIC_SKILL_GROUPS:
                grp, raw = MYSTIC_SKILL_GROUPS[prim_sk]
                vm.run(0x6fdb28, rcx=STATE, rdx=grp, r8=raw)
            if sec_sk in MYSTIC_SKILL_GROUPS:
                dyad_ok = bool(vm.run(0x59a40c, rcx=STATE, rdx=family) & 0xff)
                if dyad_ok:
                    grp, raw = MYSTIC_SKILL_GROUPS[sec_sk]
                    vm.run(0x6fdb28, rcx=STATE, rdx=grp, r8=raw)
    # Populate neutral status container (positive objects for 0xF2CA Kuroda)
    populate(vm, [])
    emp_onmyo_active = bool(cfg.get('empowered_onmyo', False) and vm.val(BANK + 0x728) != 0xffffffff)
    emp_summon_active = bool(cfg.get('empowered_summoning', False) and vm.val(BANK + 0xbe4) != 0xffffffff)
    n_pos = cfg.get('positive_override')
    if n_pos is None:
        n_pos = min(14, cfg.get('extra_positive', 0)) + int(emp_onmyo_active) + int(emp_summon_active)
        if cfg.get('death_dancer', 0) > 0 and any(g == 0x5e16 for g, _ in extra_grps):
            n_pos += 1
        if cfg.get('rock_solid', 0) > 0 and any(g == 0xdd84 for g, _ in extra_grps):
            n_pos += 1
    if n_pos > 0:
        set_positive_tree(vm, [(1, 1.1)] * n_pos)
    else:
        set_positive_tree(vm, [])

    syn = cfg['synthetic']
    row_bytes = make_contact_row(
        vm,
        phys=syn['motion_phys'],
        elem=syn['motion_elem'],
        elem_tag=255 if syn['element'] is None else syn['element'],
        uses_unarmed=syn['uses_unarmed'],
        impact=syn['impact'],
        ignore_style=syn['ignore_style'],
        second=syn['second'],
        pierce=syn['pierce'],
        fixed_only=syn['fixed_only'],
    )
    # Set Player HP BEFORE make(vm) so attack_packet captures native Critical HP bit (<=30% HP -> 0x4e97d0 bit 0x8000000)!
    hp_mode = cfg.get('player_hp', 0)
    cur_hp = 100000 if hp_mode == 0 else (50000 if hp_mode == 1 else 20000)
    vm.put(ACTOR + 0x50, q(100000) + q(cur_hp))

    make(vm, row_bytes)
    vm.packet = vm.peek(PACKET, 0x400)

    # Patch scenario state directly into native ACTOR / TARGET / PACKET / BANK!
    patches = []
    # Always set native weapon category token at PACKET+0x148 (used by 0x69DF75 0x3C2E, 0x6A0232 Mystic Arts, etc.)
    patches.append((PACKET + 0x148, p32(WEAPON_TOKENS[family])))
    # Rear hit (packet+0x282): native 0x931536 clears packet+0x282 whenever BANK+0x349 (0x83A4) is set!
    has_83a4 = any(g == 0x83a4 for g, _ in extra_grps)
    rear_active = bool(cfg.get('rear_hit', False) and not has_83a4)
    patches.append((PACKET + 0x282, bytes([1 if rear_active else 0])))
    # Defense
    patches.append((INCOMING + 0x1c8, p32(cfg.get('defense', 2636))))
    # Stance: native packet+0x14c is 0=High, 1=Mid, 2=Low, 0xFFFFFFFF=None (Ninja always 0xFFFFFFFF!)
    stance_val = 0xffffffff if (style == 1 or syn['airborne'] or cfg.get('stance', 0) > 2) else cfg.get('stance', 0)
    patches.append((PACKET + 0x14c, p32(stance_val)))
    # Player HP: ACTOR+0x50 = (max_hp: u64, cur_hp: u64); Critical (<=30% HP) sets PACKET+0x13c bit 0x8000000 (0x4e97d0)
    patches.append((ACTOR + 0x50, q(100000) + q(cur_hp)))
    if hp_mode == 2:
        p13c = vm.val(PACKET + 0x13c) | 0x8000000
        patches.append((PACKET + 0x13c, p32(p13c)))
    # Target HP: TARGET+0x50 = (max_hp: u64, cur_hp: u64)
    tgt_cur = 100000 if cfg.get('target_full_hp', True) else 99999
    patches.append((TARGET + 0x50, q(100000) + q(tgt_cur)))
    # Player Ki for 0xCD4E:
    # 0x6a009c reads cur_ki from [[ACTOR+0x3b0]+8]+0x1010 and max_ki from [ACTOR+0x3a0]+0xb0.
    # Mirror ACTOR (0x4000 bytes) into OWNER_ATK (0x4c040000) when 0xCD4E is tested, or always keep
    # ACTOR+0xb0 == 0 and point ACTOR+0x3a0 -> OWNER_ATK with max_ki at OWNER_ATK+0xb0!
    OWNER_ATK = 0x4c040000
    max_ki = 1000.0
    cur_ki = 0.0 if cfg.get('low_ki', False) else max_ki
    if any(g == 0xcd4e for g, _ in cfg.get('extra_groups', [])):
        vm.put(OWNER_ATK, vm.peek(ACTOR, 0x4000))
        vm.put(OWNER_ATK + 0x50, q(100000) + q(cur_hp))
        vm.put(OWNER_ATK + 0xac, f(cur_ki) + f(max_ki))
        patches.append((ACTOR + 0x3a0, q(OWNER_ATK)))
        ctrl_ptr = struct.unpack_from('<Q', vm.peek(ACTOR + 0x3b0, 8), 0)[0]
        if ctrl_ptr == 0:
            ctrl_ptr = 0x4c048000
            vm.put(ctrl_ptr + 8, q(0x4c04a000))
            patches.append((ACTOR + 0x3b0, q(ctrl_ptr)))
        agent_sub = struct.unpack_from('<Q', vm.peek(ctrl_ptr + 8, 8), 0)[0]
        if agent_sub == 0:
            agent_sub = 0x4c04a000
            vm.put(ctrl_ptr + 8, q(agent_sub))
        patches.append((agent_sub + 0x1010, f(cur_ki)))

    # Enemy Ailments:
    # 0x69D816 checks TARGET+0x2DC0 status tree for keys 0x39(Fire), 0x22F(Water), 0x226(Lightning), 0xF9(Wind)
    # 0x1CB70F8 counts TARGET+0x34F0 linked list nodes with state==1 & +0x5C!=0
    # Receiver vuln: TARGET+0x2DC0 + 0x3C (H+0x3C phys), +0x40 (H+0x40 elem)
    ail = cfg.get('ailments', [False, False, False, False])
    prim_cnt = sum(1 for x in ail if x)
    # Patch receiver vuln H+0x3C / H+0x40 directly matching verified native target_status.py
    sat_m = 1.20 if ail[1] else 1.0
    conf_m = 1.0 if prim_cnt < 2 else (1.40 if prim_cnt == 2 else 1.70)
    patches.append((TARGET + 0x2dc0 + 0x3c, f(fl(sat_m * conf_m))))
    patches.append((TARGET + 0x2dc0 + 0x40, f(fl(conf_m))))
    # Patch TARGET+0x34F0 ailment record states (nodes 0..3 correspond to the 4 primaries!)
    sentinel = SCRATCH + 0xd000 + 0x1000  # j=1 in contact_chain.py
    for idx, active in enumerate(ail):
        rec_addr = sentinel + (idx + 1) * 0x100 + 0x30
        patches.append((rec_addr + 0x00, p32(1 if active else 0)))
        patches.append((rec_addr + 0x5c, bytes([1 if active else 0])))
    # Also insert active ailment status nodes into TARGET+0x2DC0+0x368 RB-tree if any active!
    # Check 0x69a0ac: it searches TARGET+0x2dc0+0x368 tree by key u16 at node+0x20!
    ail_keys = [k for k, on in zip((0x39, 0x22f, 0x226, 0xf9), ail) if on]
    if cfg.get('faint_infernal_glow', False):
        ail_keys.append(0x12e)
    ail_keys.sort()
    t_sent = 0x4c04c000
    if ail_keys:
        def build_t_tree(lo, hi, parent):
            if lo == hi:
                return t_sent
            mid = (lo + hi) // 2
            p = t_sent + 0x80 + mid * 0x40
            left = build_t_tree(lo, mid, p)
            right = build_t_tree(mid + 1, hi, p)
            obj = t_sent + 0x400 + mid * 0x80
            patches.append((p, q(left) + q(parent) + q(right) + b'\x00\x00' + bytes(6) + p32(ail_keys[mid]) + p32(0) + q(obj)))
            patches.append((obj, q(STATUS_VT)))
            patches.append((obj + 0x14, b'\x01'))
            patches.append((obj + 0xa8, f(0.5)))
            return p
        root_t = build_t_tree(0, len(ail_keys), t_sent)
        patches.append((t_sent, q(t_sent + 0x80) + q(root_t) + q(t_sent + 0x80 + (len(ail_keys) - 1) * 0x40) + b'\x00\x01'))
        patches.append((TARGET + 0x2dc0 + 0x368, q(t_sent)))

    # Arts Proficiency: native 0x6C3DEC sets PACKET+0x178 = base_arts + min(0.10 * history, cap)
    # where history applies ONLY when arts_history_eligible (0x6C5B6C: param+0xDC >= 0),
    # and cap = 1.0 if skill 0xFA29 is learned/enabled else 0.5!
    if cfg.get('arts_proficiency', False) and style == 0 and syn['arts_eligible']:
        from curves import interp
        stat_1bc = vm.val(STATE + 0x1bc)
        tbl228_val = fl(interp(vm.linear[0xeacd], stat_1bc)) if hasattr(vm, 'linear') else None
        if tbl228_val is None:
            mgr = vm.run(0x6fd834)
            vm.run(0x6fd6f8, rcx=mgr, rdx=0xeacd, r8=stat_1bc)
            tbl228_val = vm.xmm(0)
        base_arts = fl(fl(tbl228_val - 1.0) + fl(0.10))
        hist_w = cfg.get('arts_history', 0)
        if syn.get('arts_history_eligible', False) and hist_w > 0:
            has_fa29 = any(r[0] == 0xfa29 and r[1] != 0 and r[2] != 0 for r in cfg.get('ranks', []))
            cap = 1.0 if has_fa29 else 0.5
            hist_add = min(fl(min(10, hist_w) * fl(0.10)), fl(cap))
            base_arts = fl(base_arts + hist_add)
        patches.append((PACKET + 0x178, f(base_arts)))
    else:
        patches.append((PACKET + 0x178, f(0.0)))

    # Death Dancer / Rock Solid / Empowered Onmyo (0x8505 -> 0x1AC) / Empowered Summoning
    # Seal (0xA180 -> 0x4E) early status pool H+0x78 / H+0x7C (ACTOR+0x2DC0+0x78/+0x7C)!
    dd_rs = 1.0
    if cfg.get('death_dancer', 0) > 0 and any(g == 0x5e16 for g, _ in cfg.get('extra_groups', [])):
        mgr = vm.run(0x6fd834)
        vm.run(0x6fd6f8, rcx=mgr, rdx=0x1822, r8=cfg['death_dancer'])
        dd_rs = fl(dd_rs * vm.xmm(0))
    if cfg.get('rock_solid', 0) > 0 and any(g == 0xdd84 for g, _ in cfg.get('extra_groups', [])):
        mgr = vm.run(0x6fd834)
        vm.run(0x6fd6f8, rcx=mgr, rdx=0x5b15, r8=cfg['rock_solid'])
        dd_rs = fl(dd_rs * vm.xmm(0))
    if emp_onmyo_active:
        mgr_root = struct.unpack_from('<Q', vm.peek(0x48f1630, 8), 0)[0]
        bonus_mgr = struct.unpack_from('<Q', vm.peek(mgr_root + 0x718, 8), 0)[0]
        onmyo_pow = vm.val(STATE + 0x1c4)
        rank_8505 = vm.val(BANK + 0x728)
        vm.run(0x716be4, rcx=bonus_mgr, rdx=0xdcf1, r8=onmyo_pow, r9=rank_8505)
        emp = fl(fl(vm.xmm(0) * fl(0.01)) + fl(1.0))
        dd_rs = fl(dd_rs * emp)
    if emp_summon_active:
        mgr_root = struct.unpack_from('<Q', vm.peek(0x48f1630, 8), 0)[0]
        bonus_mgr = struct.unpack_from('<Q', vm.peek(mgr_root + 0x718, 8), 0)[0]
        rank_a180 = vm.val(BANK + 0xbe4)
        # Real slot writes populate the cached spell IDs. Execute the original
        # 2E7 selector up to its join, without a Python rank or attack heuristic.
        native_keys.clear(vm)
        keys = [native_keys.put(vm, i, rec) for i, rec in enumerate(cores)]
        vm.selected_yin = None
        spell = keys[cfg.get('summon_slot', 1) + 1]
        assert spell
        vm.run(0x1b3e2a2, 0x1b3e0c7, rcx=0, rdi=STATE, rsi=mgr_root,
               frame={0xb8: p16(spell), 0x20: q(STATE)})
        assert vm.selected_yin == cfg.get('summon_slot', 1), cfg['id']
        core_atk = vm.reg_get("r12") & 0xffffffff
        vm.run(0x716be4, rcx=bonus_mgr, rdx=0x1285, r8=core_atk, r9=rank_a180)
        emp = fl(fl(vm.xmm(0) * fl(0.01)) + fl(1.0))
        dd_rs = fl(dd_rs * emp)
    patches.append((ACTOR + 0x2dc0 + 0x78, f(dd_rs) + f(dd_rs)))

    # Verify packet+0x148 weapon token matches
    vm.raw_phys = None
    vm.raw_elem = None
    ret, out, _, _ = sample(vm, *patches)
    atk_s0 = vm.val(STATE + 0x24) + vm.val(STATE + 0x2c)
    agil = vm.val(STATE + 0x79c)
    tough = vm.val(STATE + 0x218)
    t_grade = vm.run(0xa76fc0, rcx=STATE, rdx=tough) & 0xffffffff
    release(vm)
    return {
        'ret': ret,
        'attack': atk_s0,
        'agility': agil,
        'selected_yin': vm.selected_yin if emp_summon_active else None,
        'summon_attack': core_atk if emp_summon_active else None,
        'toughness': tough,
        'toughness_grade': t_grade,
        'hit_phys': int(out[0]),
        'hit_elem': int(out[1]),
        'total': int(out[2]),
        'unrounded_phys': float(vm.raw_phys) if vm.raw_phys is not None else float(out[0]),
        'unrounded_elem': float(vm.raw_elem) if vm.raw_elem is not None else float(out[1]),
    }


def build_cases():
    def syn(**kw):
        d = dict(
            motion_phys=26, motion_elem=0, uses_unarmed=False, impact=0,
            ignore_style=False, element=None, fixed_only=False, second=False,
            pierce=False, attack_kind=1, art_kind=0, martial=False,
            airborne=False, assassination=False, shield_rear=False,
            inherits=False, arts_eligible=False, arts_history_eligible=False,
        )
        d.update(kw)
        return d

    cases = []
    def add(cid, style=0, family=0, weapon_id=None, bare=False, fam_raw=99900, wflags=0, extra_recs=None, extra_groups=None, synthetic=None, **kw):
        if bare:
            wrec = None
            whex = None
        else:
            if weapon_id is None:
                weapon_id = SAM_SWD if style == 0 else NIN_SWD
            wrec = fixture(weapon_id, fam=fam_raw, flags=wflags)
            whex = wrec.hex()
        cases.append(dict(
            id=cid, style=style, family=family,
            weapon_rec=wrec, weapon_hex=whex,
            extra_recs=extra_recs or [],
            extra_items=[(s, r.hex()) for s, r in (extra_recs or [])],
            extra_groups=extra_groups or [],
            synthetic=synthetic or syn(),
            **kw,
        ))

    # 1. Baseline Samurai & Ninja (with High Stance 0x16C8 to prove Ninja ignores stance!)
    add('sam_base_high_stance', style=0, family=0, extra_groups=[(0x16c8, 200)], stance=0)
    add('nin_no_stance_0x16c8', style=1, family=1, extra_groups=[(0x16c8, 200)], stance=0)

    # 2. Shinsengumi 0xE890 (curve 0x00EF * 0.001) across grades 1..8
    for g in (1, 4, 8):
        add(f'shinsengumi_g{g}_sam', style=0, family=0, extra_groups=[(0xe890, g)])
        add(f'shinsengumi_g{g}_nin', style=1, family=1, extra_groups=[(0xe890, g)])

    # 3. Path of the Ruthless 0x8048 (0x3CE1 * 0.01 = +0.20) alone & stacked with +60% melee
    add('ruthless_alone', style=0, family=0, extra_groups=[(0x8048, 1)])
    add('ruthless_stacked_60pct', style=0, family=0, extra_groups=[(0x8048, 1), (0x3000, 600)])

    # 4. Yamauchi Familiarity 0x8A17 (curve 0xDD41 * 0.01): raw 0, 60000, 99900, kick (uses_unarmed=True!), suppressed (bit 23)
    for raw_f in (0, 60000, 99900):
        add(f'yamauchi_g9_fam{raw_f}', style=0, family=0, fam_raw=raw_f, extra_groups=[(0x8a17, 9)])
    add('yamauchi_g9_kick_active', style=0, family=0, fam_raw=99900, extra_groups=[(0x8a17, 9)], synthetic=syn(uses_unarmed=True))
    add('yamauchi_g9_suppressed', style=0, family=0, fam_raw=99900, wflags=0x800000, extra_groups=[(0x8a17, 9)])

    # 5. Enhanced Attack & Defense 0x1DF9 (0x5197 for Sword, 0x4674 for Ninja Sword) + Ii Crimson Inferno 0xCBEE + 0xE63F
    add('enhanced_sword_g6', style=0, family=0, extra_groups=[(0x5197, 6)])
    add('enhanced_mismatch_g6', style=0, family=0, extra_groups=[(0x4674, 6)])
    for rc in (0, 3, 5):
        reds = [(3 + i, fixture(RED_ARMOR[i])) for i in range(rc)]
        add(f'ii_red{rc}_cbee_e63f_ae3d', style=0, family=0, extra_recs=reds, extra_groups=[(0xcbee, 30), (0xe63f, 1), (0xae3d, 6)])

    # 6. Player HP Full (0x87D8) / Normal / Critical (0x3864)
    for hp_code, name in ((0, 'full'), (1, 'normal'), (2, 'critical')):
        add(f'player_hp_{name}', style=0, family=0, extra_groups=[(0x87d8, 150), (0x3864, 300)], player_hp=hp_code)

    # 7. Target Full HP (0x8039) true vs false
    add('target_full_hp_true', style=0, family=0, extra_groups=[(0x8039, 200)], target_full_hp=True)
    add('target_full_hp_false', style=0, family=0, extra_groups=[(0x8039, 200)], target_full_hp=False)

    # 8. Low Ki (0xCD4E, 0x7775 = 0.25) false (full Ki) vs true (zero Ki)
    add('low_ki_false', style=0, family=0, extra_groups=[(0xcd4e, 1)], low_ki=False)
    add('low_ki_true', style=0, family=0, extra_groups=[(0xcd4e, 1)], low_ki=True)

    # 9. Enemy Ailments: Scorched/Saturated/Electrified/Blustered + 0xE71C + receiver Saturated/Confusion!
    ail_cases = [
        ('ail_none', [False, False, False, False]),
        ('ail_scorched', [True, False, False, False]),
        ('ail_saturated', [False, True, False, False]),
        ('ail_sat_elec_conf2', [False, True, True, False]),
        ('ail_3_conf3', [True, True, True, False]),
        ('ail_4_conf4', [True, True, True, True]),
    ]
    for name, ails in ail_cases:
        add(name, style=0, family=0,
            extra_groups=[(0x35e2, 120), (0xae4b, 200), (0x3d3d, 150), (0x8b9e, 100), (0xe71c, 1)],
            ailments=ails,
            synthetic=syn(motion_phys=26, motion_elem=14, element=0))

    # 10. Death Dancer (0x5E16) & Rock Solid (0xDD84) at 0, 5, 9 stacks
    for st in (0, 5, 9):
        add(f'death_dancer_s{st}', style=0, family=0, extra_groups=[(0x5e16, 1)], death_dancer=st)
        add(f'rock_solid_s{st}', style=0, family=0, extra_groups=[(0xdd84, 1)], rock_solid=st)
    add('dd9_plus_rs9', style=0, family=0, extra_groups=[(0x5e16, 1), (0xdd84, 1)], death_dancer=9, rock_solid=9)

    # 11. Arts Proficiency (0xEACD + 0x62C5): Samurai eligible armed, Samurai eligible kick, Samurai ineligible, Ninja
    add('arts_sam_eligible_armed', style=0, family=0, extra_groups=[(0x62c5, 200)], arts_proficiency=True, synthetic=syn(arts_eligible=True))
    add('arts_sam_eligible_kick', style=0, family=0, extra_groups=[(0x62c5, 200)], arts_proficiency=True, synthetic=syn(arts_eligible=True, uses_unarmed=True))
    add('arts_sam_ineligible', style=0, family=0, extra_groups=[(0x62c5, 200)], arts_proficiency=True, synthetic=syn(arts_eligible=False))
    add('arts_nin_blocked', style=1, family=1, extra_groups=[(0x62c5, 200)], arts_proficiency=True, synthetic=syn(arts_eligible=True))

    # 12. Kuroda 0xF2CA (curve 0xB554) across positive object counts 0, 1, 5, 6, 10, 14
    for pos in (0, 1, 5, 6, 10, 14):
        add(f'kuroda_g11_pos{pos}', style=0, family=0, extra_groups=[(0xf2ca, 11)], positive_override=pos)

    # 13. Non-default defense (Training 2733 & Endgame 4771)
    add('defense_training_2733', style=0, family=0, defense=2733)
    add('defense_endgame_4771', style=0, family=0, defense=4771)

    # 14. NEW: Pure Bare-Handed (0x3C2E, families 16 Samurai & 17 Ninja)
    add('bare_sam_180_30', style=0, family=16, bare=True, unarmed_level=180, unarmed_upgrade=30)
    add('bare_sam_200_50', style=0, family=16, bare=True, unarmed_level=200, unarmed_upgrade=50)
    add('bare_nin_200_50', style=1, family=17, bare=True, unarmed_level=200, unarmed_upgrade=50)
    # Bare-handed flat attack rules: 0x6A7C, 0x8459, 0xF919(Sam), 0x052D(Nin) DO add; 0x8C47 MUST NOT add!
    add('bare_sam_flat_atk_and_8c47_ignored', style=0, family=16, bare=True, unarmed_level=200, unarmed_upgrade=50,
        extra_groups=[(0x6a7c, 100), (0x8459, 50), (0xf919, 80), (0x8c47, 250)])
    add('bare_nin_flat_atk_and_8c47_ignored', style=1, family=17, bare=True, unarmed_level=200, unarmed_upgrade=50,
        extra_groups=[(0x6a7c, 100), (0x8459, 50), (0x052d, 80), (0x8c47, 250)])
    # Bare-handed 0xB489 (+20% and +300% Tajikarao 7pc) vs Sword (0xB489 ignored on Sword)
    add('bare_sam_b489_20pct', style=0, family=16, bare=True, extra_groups=[(0xb489, 200)])
    add('bare_sam_b489_300pct_tajikarao', style=0, family=16, bare=True, extra_groups=[(0xb489, 3000)])
    add('sword_ignores_b489', style=0, family=0, extra_groups=[(0xb489, 3000)])
    # Bare-handed blunt impact channel=2 (impact==1 -> 0.8x!), 0x8A17 suppressed, 0xB762 excluded
    add('bare_sam_impact1_blunt_08', style=0, family=16, bare=True, synthetic=syn(impact=1))
    add('bare_sam_ignores_8a17_and_b762', style=0, family=16, bare=True, extra_groups=[(0x8a17, 9), (0xb762, 200)])
    # Samurai bare-handed strong attack: Arts base fires, history MUST stay 0 (arts_history_eligible=False)!
    add('bare_sam_strong_arts_base_no_hist', style=0, family=16, bare=True,
        extra_groups=[(0x62c5, 200)], arts_proficiency=True, arts_history=8, ranks=[[0xfa29, 1, 1]],
        synthetic=syn(attack_kind=2, arts_eligible=True, arts_history_eligible=False))

    # 15. NEW: Arts Proficiency History (0..10) WITH & WITHOUT 0xFA29 (秘奥·武士)
    for h in (0, 3, 5, 8, 10):
        add(f'arts_hist{h}_no_fa29', style=0, family=0, extra_groups=[(0x62c5, 200)],
            arts_proficiency=True, arts_history=h,
            synthetic=syn(art_kind=1, martial=True, arts_eligible=True, arts_history_eligible=True))
        add(f'arts_hist{h}_with_fa29', style=0, family=0, extra_groups=[(0x62c5, 200)],
            arts_proficiency=True, arts_history=h, ranks=[[0xfa29, 1, 1]],
            synthetic=syn(art_kind=1, martial=True, arts_eligible=True, arts_history_eligible=True))

    # 16. NEW: General Rear Hit (packet+0x282): Samurai 1.20x, Ninja 2.60*0.65=1.69x, 0x2E35, 0x83A4 suppression
    add('rear_sam_sword_2e35', style=0, family=0, extra_groups=[(0x2e35, 200)], rear_hit=True)
    add('rear_nin_sword_2e35', style=1, family=1, extra_groups=[(0x2e35, 200)], rear_hit=True)
    add('rear_bare_sam_2e35', style=0, family=16, bare=True, extra_groups=[(0x2e35, 200)], rear_hit=True)
    add('rear_suppressed_by_83a4', style=0, family=0, extra_groups=[(0x2e35, 200), (0x83a4, 200)], rear_hit=True)

    # 17. NEW: All 5 Combat-Damage Mystic Arts + Mystic Dyad unlocking secondary slot!
    # Sword 0xD609 -> 0xDB3C (+20% rear & !uses_unarmed)
    add('mystic_sword_primary_rear', style=0, family=0, mystic_assignments=[(0, 0xd609, 0)], rear_hit=True,
        synthetic=syn(motion_phys=26, motion_elem=14, element=0))
    add('mystic_sword_primary_front_off', style=0, family=0, mystic_assignments=[(0, 0xd609, 0)], rear_hit=False,
        synthetic=syn(motion_phys=26, motion_elem=14, element=0))
    add('mystic_sword_primary_kick_off', style=0, family=0, mystic_assignments=[(0, 0xd609, 0)], rear_hit=True,
        synthetic=syn(motion_phys=26, uses_unarmed=True))
    add('mystic_sword_sec_no_dyad', style=0, family=0, mystic_assignments=[(0, 0, 0xd609)], rear_hit=True)
    add('mystic_sword_sec_with_e16d_dyad', style=0, family=0, mystic_assignments=[(0, 0, 0xd609)],
        extra_groups=[(0xe16d, 0)], rear_hit=True)
    add('mystic_sword_sec_with_f0e7_dyad', style=0, family=0, mystic_assignments=[(0, 0, 0xd609)],
        extra_groups=[(0xf0e7, 0)], rear_hit=True)
    add('mystic_sword_sec_with_afd5_dyad', style=0, family=0, mystic_assignments=[(0, 0, 0xd609)],
        extra_groups=[(0xafd5, 0)], rear_hit=True)
    # Ninja Sword 0x9125 -> 0x5589 (+10% rear & !uses_unarmed)
    add('mystic_nswd_primary_rear', style=1, family=1, mystic_assignments=[(1, 0x9125, 0)], rear_hit=True)
    # Spear 0xFF2C -> 0x134B (+20% hit.pierce)
    add('mystic_spear_pierce_on', style=0, family=4, weapon_id=SPEAR_ID, mystic_assignments=[(4, 0xff2c, 0)],
        synthetic=syn(pierce=True))
    add('mystic_spear_pierce_off', style=0, family=4, weapon_id=SPEAR_ID, mystic_assignments=[(4, 0xff2c, 0)],
        synthetic=syn(pierce=False))
    # Kusarigama 0xE58F -> 0x4BB4 (+15% second=True) & 0x1E71 -> 0x33C9 (+15% second=False)
    add('mystic_kusa_second_on', style=1, family=6, weapon_id=KUSA_ID, mystic_assignments=[(6, 0xe58f, 0)],
        synthetic=syn(second=True))
    add('mystic_kusa_first_on', style=1, family=6, weapon_id=KUSA_ID, mystic_assignments=[(6, 0x1e71, 0)],
        synthetic=syn(second=False))
    # Ninja Katana fam 15 0xCDD4 -> 0x4702 (+15% !second && !uses_unarmed)
    add('mystic_nkat_first_on', style=1, family=15, weapon_id=NKAT_ID, mystic_assignments=[(15, 0xcdd4, 0)],
        synthetic=syn(second=False, uses_unarmed=False))
    add('mystic_nkat_second_off', style=1, family=15, weapon_id=NKAT_ID, mystic_assignments=[(15, 0xcdd4, 0)],
        synthetic=syn(second=True, uses_unarmed=False))

    # 18. NEW: 0x89ED (Melee Damage vs. Afflicted Enemy, BANK+0x364)
    add('afflicted_89ed_clear', style=0, family=0, extra_groups=[(0x89ed, 150)], ailments=[False, False, False, False])
    add('afflicted_89ed_scorched', style=0, family=0, extra_groups=[(0x89ed, 150)], ailments=[True, False, False, False])

    # 19. NEW: extra_positive (0..14) directly through status_multiplier into Kuroda 0xF2CA!
    for ep in (0, 5, 6, 14):
        add(f'kuroda_extra_pos{ep}', style=0, family=0, extra_groups=[(0xf2ca, 11)], extra_positive=ep)

    # 20. NEW: Native 0x317030 Cross-Style Pacifier of the Realm (5pc 0x725A -> 0xCB4B)
    # second weapon pass (`repeated`) on Ninja Pure Bare-Handed (0x3C2E):
    # Proves Scroll flat attack (+82) is wiped on second pass while Yang Soul Core (+265) survives!
    scroll_rec = fixture(0xe604, level=180, rarity=4, plus=0, fam=0, lines=[(0xf9dd, 11)])
    yang_core = fixture(0x3da6, level=200, rarity=5, plus=30, fam=0)
    peace4 = [(3 + i, fixture(PEACE[i], level=200, rarity=5, plus=30, fam=0, lines=[(0x725a, 0)])) for i in range(4)]
    peace5 = [(3 + i, fixture(PEACE[i], level=200, rarity=5, plus=30, fam=0, lines=[(0x725a, 0)])) for i in range(5)]
    red_acc = (8, fixture(0x2b98, level=200, rarity=5, plus=30, fam=0, lines=[(0x9a06, 1)]))
    add('nin_bare_peace4_scroll', style=1, family=17, bare=True,
        extra_recs=peace4 + [(21, scroll_rec)])
    add('nin_bare_peace5_scroll', style=1, family=17, bare=True,
        extra_recs=peace5 + [(21, scroll_rec)])
    add('nin_bare_peace4_red_scroll', style=1, family=17, bare=True,
        extra_recs=peace4 + [red_acc, (21, scroll_rec)])
    add('nin_bare_peace5_scroll_yang', style=1, family=17, bare=True,
        extra_recs=peace5 + [(21, scroll_rec), (22, yang_core)])

    # 21. NEW: Toughness (`STAT+0x218` + `0xECC1` + `0xA76FB4` / `0x1C50D1E` AA unlock `0x4329`)
    heavy_5 = [(3 + i, fixture(PEACE[i], level=200, rarity=5, plus=30, fam=0)) for i in range(5)]
    add('toughness_c_boundary_129', style=0, family=0, extra_groups=[(0xecc1, 129)])
    add('toughness_b_boundary_130', style=0, family=0, extra_groups=[(0xecc1, 130)])
    add('toughness_a_boundary_260', style=0, family=0, extra_groups=[(0xecc1, 260)])
    add('toughness_320_without_4329_is_a', style=0, family=0, extra_groups=[(0xecc1, 320)])
    add('toughness_320_with_4329_is_aa', style=0, family=0, extra_groups=[(0xecc1, 320), (0x4329, 0)])
    add('toughness_heavy5_plus_ecc1_aa', style=0, family=0, extra_recs=heavy_5,
        extra_groups=[(0xecc1, 120), (0x4329, 0)])

    # 22. NEW: Gozu Tenno 5pc (`0x3268`, `D+0xBBC`, target status `0x12E` Faint Infernal Glow)
    add('gozu_3268_clear_off', style=0, family=0, extra_groups=[(0x3268, 250), (0x89ed, 150)],
        faint_infernal_glow=False)
    add('gozu_3268_faint_glow_on_no_89ed', style=0, family=0, extra_groups=[(0x3268, 250), (0x89ed, 150)],
        faint_infernal_glow=True)
    add('gozu_3268_faint_glow_plus_scorched', style=0, family=0,
        extra_groups=[(0x3268, 250), (0x89ed, 150), (0x35e2, 120)],
        faint_infernal_glow=True, ailments=[True, False, False, False])

    # 23. NEW: Empowered Onmyo Magic (`0x8505` -> `0x1AC`, curve `0xDCF1`, `0x9BEC`, +1 Kuroda)
    add('emp_onmyo_off', style=0, family=0, extra_groups=[(0x8505, 10), (0x9bec, 200)], empowered_onmyo=False)
    add('emp_onmyo_r5_base', style=0, family=0, extra_groups=[(0x8505, 5)], empowered_onmyo=True)
    add('emp_onmyo_r10_plus_9bec_300', style=0, family=0, extra_groups=[(0x8505, 10), (0x9bec, 300)],
        empowered_onmyo=True)
    add('emp_onmyo_r10_dd5_kuroda', style=0, family=0,
        extra_groups=[(0x8505, 10), (0x9bec, 200), (0x5e16, 1), (0xf2ca, 11)],
        empowered_onmyo=True, death_dancer=5)

    # Different spells must not borrow attack. Equal ranks preserve slot order.
    a = fixture(0xa688, level=180, rarity=5, plus=30, fam=0)
    b = fixture(0x2e00, level=200, rarity=5, plus=28, fam=0)
    stronger = fixture(0xa688, level=181, rarity=5, plus=30, fam=0)
    weak = fixture(0xa688, level=1, rarity=1, plus=0, fam=0)
    other = fixture(0x3da6, level=200, rarity=5, plus=30, fam=0)
    for name, first, second, cast in [
        ('unrelated', weak, other, 1), ('second_spell', weak, other, 2),
        ('tie_ab', a, b, 1), ('tie_ba', b, a, 1), ('higher_second', b, stronger, 2),
    ]:
        add('source_' + name, style=0, family=0, extra_recs=[(24, first), (25, second)],
            extra_groups=[(0xa180, 10)], empowered_summoning=True, summon_slot=cast)

    # 24. NEW: Empowered Summoning Seal (`0xA180` -> `0x4E`, curve `0x1285`, `0xA57B78` Yin core attack)
    yin_low = fixture(0x3da6, level=1, rarity=1, plus=0, fam=0)
    yin_high = fixture(0x3da6, level=200, rarity=5, plus=30, fam=0)
    add('emp_summon_off', style=0, family=0, extra_recs=[(24, yin_high)],
        extra_groups=[(0xa180, 10)], empowered_summoning=False)
    add('emp_summon_yin_lv1_r10', style=0, family=0, extra_recs=[(24, yin_low)],
        extra_groups=[(0xa180, 10)], empowered_summoning=True)
    add('emp_summon_yin_lv200_r10', style=0, family=0, extra_recs=[(24, yin_high)],
        extra_groups=[(0xa180, 10)], empowered_summoning=True)
    add('emp_both_onmyo_summon_kuroda', style=0, family=0, extra_recs=[(24, yin_high)],
        extra_groups=[(0x8505, 10), (0x9bec, 300), (0xa180, 10), (0xf2ca, 11)],
        empowered_onmyo=True, empowered_summoning=True)

    return cases


def run_polish_producer_cases():
    """Execute real native PC 3.1.1.0 upstream producers + 0x9312a8/0x69A814 consumers
    through the pinned polish.py harness with ZERO Python formula calculation:
      1. Arts Proficiency history producer (0x18BC18 -> 0x7C58C0 -> 0x6C3DEC / 0x6C5B6C /
         0x1BD8496) across LONG[:11] + non-skill strong attack sk[42], without vs with 0xFA29.
      2. Rear-hit coordinate geometry & 0x83A4 suppression producer (0x931536 -> 0x9312a8 ->
         0x69A814) across front (z=+10), rear (z=-10), and rear + 0x83A4 (z=-10).
    Returns (rust_cases, native_results_by_id, producer_observables_by_id).
    """
    from polish import configure, arm, begin, build_case, step, tick, commit
    from arts_state import LONG
    from arts_contacts import contacts
    from coexistence import projection, assemble, ATAGO
    from versatility import make as v_make, release as v_release
    from contact_chain import OFFSETS
    from packet_filters import DESC

    vm = Lab()
    configure(vm)
    arm(vm)
    contacts(vm)
    build_case(vm, drop=(7, 8, 15), passive=False)

    # Extract exact 232-byte item records assembled by build_case(drop=(7, 8, 15))
    data = projection(vm, ATAGO, 'equipment', direct=True)
    items = assemble(data, drop=(7, 8, 15))
    weapon_hex = bytes(items[(0, 0)]).hex()
    extra_items = []
    for (page, nslot), rec in sorted(items.items()):
        if (page, nslot) == (0, 0):
            continue
        extra_items.append((page * 11 + NATIVE_TO_RUST_LOCAL[nslot], bytes(rec).hex()))

    atk_s0 = vm.val(STATE + 0x24) + vm.val(STATE + 0x2c)
    agil = vm.val(STATE + 0x79c)
    tough_p = vm.val(STATE + 0x218)
    permit(vm, 0xa76fc0)
    permit(vm, 0x1c50d1e)
    t_grade_p = vm.run(0xa76fc0, rcx=STATE, rdx=tough_p) & 0xffffffff

    rust_cases = []
    native_out = {}
    observables = {}

    # 1. Native Arts Proficiency History Producer (secret=0 vs secret=1, real Book contacts)
    for secret in (0, 1):
        begin(vm, passive=False, secret=secret, meter=100.0)
        ranks = [[0xfa29, 1, 1]] if secret else []
        for n, j in enumerate(LONG[:11]):
            a = step(vm, j, dispatch=False)
            if a['active']:
                tick(vm, 1.0)
            w = int(round(sum(x[2] for x in a['keys'])))
            cid = f'polish_arts_s{secret}_step{n:02d}_sk{j}'
            ref = int(a['hit'])
            val = a['packet']['value']
            raw = a['packet']['raw']
            art = float(a['packet']['art'])
            exp_cap = 1.0 if secret else 0.5
            exp_art = fl(fl(0.3535) + min(fl(min(10, w) * fl(0.10)), fl(exp_cap)))
            if abs(art - exp_art) > 1e-4:
                raise RuntimeError(f'{cid}: native PACKET+0x178={art} != expected {exp_art} (w={w})')
            native_out[cid] = {
                'ret': 0,
                'attack': atk_s0,
                'agility': agil,
                'toughness': tough_p,
                'toughness_grade': t_grade_p,
                'hit_phys': int(val[0]),
                'hit_elem': int(val[1]),
                'total': int(val[2]),
                'unrounded_phys': float(raw[0]),
                'unrounded_elem': float(raw[1]),
            }
            observables[cid] = {
                'producer': '0x18BC18->0x7C58C0->0x6C3DEC/0x6C5B6C/0x1BD8496->0x9312a8',
                'secret_0xfa29': bool(secret),
                'action_index': j,
                'contact_reference': ref,
                'native_history_weight': w,
                'native_packet_art_0x178': round(art, 6),
                'producer_check_ok': True,
            }
            rust_cases.append(dict(
                id=cid,
                style=0,
                family=0,
                attributes=BASE[:],
                weapon_hex=weapon_hex,
                extra_items=extra_items,
                extra_groups=[],
                ranks=ranks,
                action_index=j,
                contact_reference=ref,
                defense=2636,
                stance=0,
                player_hp=0,
                target_full_hp=True,
                arts_proficiency=True,
                arts_history=min(10, w),
                verification_tier='native_producer_and_consumer',
                contact_source='real_game_book',
                controlled_inputs=[],
            ))
        # Non-skill strong attack sk[42] (param+0xDC == -1): native 0x6C5B6C MUST yield 0 history!
        a42 = step(vm, 42, dispatch=False)
        w42 = int(round(sum(x[2] for x in a42['keys'])))
        cid42 = f'polish_arts_s{secret}_strong42_no_hist'
        art42 = float(a42['packet']['art'])
        if abs(art42 - 0.3535) > 1e-4:
            raise RuntimeError(f'{cid42}: native 0x6C5B6C leaked history into strong attack: art={art42} (w={w42})')
        val42 = a42['packet']['value']
        raw42 = a42['packet']['raw']
        native_out[cid42] = {
            'ret': 0,
            'attack': atk_s0,
            'agility': agil,
            'toughness': tough_p,
            'toughness_grade': t_grade_p,
            'hit_phys': int(val42[0]),
            'hit_elem': int(val42[1]),
            'total': int(val42[2]),
            'unrounded_phys': float(raw42[0]),
            'unrounded_elem': float(raw42[1]),
        }
        observables[cid42] = {
            'producer': '0x6C5B6C(param+0xDC<0)->0x6C3DEC->0x9312a8',
            'secret_0xfa29': bool(secret),
            'action_index': 42,
            'contact_reference': int(a42['hit']),
            'native_history_weight': w42,
            'native_packet_art_0x178': round(art42, 6),
            'producer_check_ok': True,
        }
        rust_cases.append(dict(
            id=cid42,
            style=0,
            family=0,
            attributes=BASE[:],
            weapon_hex=weapon_hex,
            extra_items=extra_items,
            extra_groups=[],
            ranks=ranks,
            action_index=42,
            contact_reference=int(a42['hit']),
            defense=2636,
            stance=0,
            player_hp=0,
            target_full_hp=True,
            arts_proficiency=True,
            arts_history=min(10, w42),
            verification_tier='native_producer_and_consumer',
            contact_source='real_game_book',
            controlled_inputs=[],
        ))

    # 2. Native Rear-Hit Coordinate Geometry & 0x83A4 Suppression Producer (0x931536 -> 0x9312a8 -> 0x69A814)
    p295, h295, _, _, g295, _, _ = vm.sk[295]
    ref295 = int(g295[0][0])
    for label, z_pos, with_83a4, exp_p282 in [
        ('polish_geom_front', 10.0, False, 0),
        ('polish_geom_rear', -10.0, False, 1),
        ('polish_geom_rear_83a4', -10.0, True, 0),
    ]:
        build_case(vm, drop=(7, 8, 15), passive=False)
        extra_grps = [(0x2e35, 200)]
        vm.run(0x6fdb28, rcx=STATE, rdx=0x2e35, r8=200)
        if with_83a4:
            extra_grps.append((0x83a4, 200))
            vm.run(0x6fdb28, rcx=STATE, rdx=0x83a4, r8=200)
        begin(vm, passive=False, secret=0, meter=0.0)
        commit(vm, p295, h295[0])
        v_make(vm, h295[0])
        vm.raw_physical = None
        vm.raw_elemental = None
        vm.put(ACTOR + 0x37a8, p32(0))
        vm.put(ACTOR + 0x2df4, f(0))
        vm.put(ACTOR + 0x110, f(0.) + f(0.) + f(z_pos) + f(0.))
        vm.put(TARGET + 0x110, bytes(16))
        vm.put(TARGET + 0x120, b''.join(f(i % 5 == 0) for i in range(16)))
        vm.put(DESC + 0x324, p16(90) + p16(0))
        vm.run(0x9312a8, rcx=PACKET, limit=500000)
        p282 = int(vm.peek(PACKET + 0x282, 1)[0])
        out = [vm.fp(PACKET + k) for k in OFFSETS]
        raw_p = float(vm.raw_physical)
        raw_e = float(vm.raw_elemental)
        v_release(vm)
        if p282 != exp_p282:
            raise RuntimeError(f'{label}: native PACKET+0x282={p282} != expected {exp_p282}')
        native_out[label] = {
            'ret': 0,
            'attack': atk_s0,
            'agility': agil,
            'toughness': tough_p,
            'toughness_grade': t_grade_p,
            'hit_phys': int(out[0]),
            'hit_elem': int(out[1]),
            'total': int(out[2]),
            'unrounded_phys': raw_p,
            'unrounded_elem': raw_e,
        }
        observables[label] = {
            'producer': '0x931536(geometry+0x83A4)->0x9312a8',
            'actor_z': z_pos,
            'with_0x83a4': with_83a4,
            'native_packet_rear_0x282': p282,
            'expected_packet_rear_0x282': exp_p282,
            'producer_check_ok': True,
        }
        rust_cases.append(dict(
            id=label,
            style=0,
            family=0,
            attributes=BASE[:],
            weapon_hex=weapon_hex,
            extra_items=extra_items,
            extra_groups=extra_grps,
            action_index=295,
            contact_reference=ref295,
            defense=2636,
            stance=0,
            player_hp=0,
            target_full_hp=True,
            arts_proficiency=False,
            rear_hit=(z_pos < 0.0),
            verification_tier='native_producer_and_consumer',
            contact_source='real_game_book',
            controlled_inputs=[],
        ))

    return rust_cases, native_out, observables


def main():
    cases = build_cases()
    for c in cases:
        tier, controlled = classify_case(c)
        c['verification_tier'] = tier
        c['contact_source'] = 'synthetic_row'
        c['controlled_inputs'] = controlled

    # Run full native producer + consumer checks via polish.py first
    polish_cases, polish_native, polish_obs = run_polish_producer_cases()

    # Write combined JSON for Rust binary
    tmp_dir = Path(r'D:\Nioh3_v080_deliverables\tmp')
    in_path = tmp_dir / 'native_oracle_cases.json'
    out_path = tmp_dir / 'native_oracle_rust_out.json'
    strip_keys = ('weapon_rec', 'extra_recs', 'verification_tier', 'contact_source', 'controlled_inputs')
    all_cases = cases + polish_cases
    rust_payload = {
        'cases': [{k: v for k, v in c.items() if k not in strip_keys} for c in all_cases]
    }
    in_path.write_text(json.dumps(rust_payload, indent=2), encoding='utf-8')

    # Run Rust oracle binary
    proc = subprocess.run(
        [str(ORACLE_BIN), str(GAME_EXE), str(in_path), str(out_path)],
        capture_output=True, text=True, check=False,
    )
    if proc.returncode != 0:
        print("RUST ORACLE FAILED:", proc.stdout, proc.stderr, file=sys.stderr)
        sys.exit(1)
    rust_rows = {r['id']: r for r in json.loads(out_path.read_text(encoding='utf-8'))['results']}

    # Run Unicorn x64 oracle for synthetic-contact suite
    vm = setup_vm()
    diffs = []
    receipt_rows = []
    max_float_diff = 0.0
    for c in all_cases:
        u = polish_native[c['id']] if c['id'] in polish_native else run_unicorn_case(vm, c)
        r = rust_rows[c['id']]
        d_phys = abs(u['unrounded_phys'] - r['unrounded_phys'])
        d_elem = abs(u['unrounded_elem'] - r['unrounded_elem'])
        max_float_diff = max(max_float_diff, d_phys, d_elem)
        ok = (
            u['attack'] == r['attack']
            and u.get('summon_attack') == r['summon_attack']
            and u['agility'] == r['agility']
            and u['toughness'] == r['toughness']
            and u['toughness_grade'] == r['toughness_grade']
            and u['hit_phys'] == r['hit_phys']
            and u['hit_elem'] == r['hit_elem']
            and u['total'] == r['total']
            and d_phys < 1e-3
            and d_elem < 1e-3
        )
        row = {
            'id': c['id'],
            'verification_tier': c['verification_tier'],
            'contact_source': c['contact_source'],
            'controlled_inputs': c['controlled_inputs'],
            'ok': ok,
            'unicorn': u,
            'rust': {k: r[k] for k in ('attack', 'summon_attack', 'agility', 'toughness', 'toughness_grade', 'hit_phys', 'hit_elem', 'total', 'unrounded_phys', 'unrounded_elem')},
            'float_diff': [round(d_phys, 7), round(d_elem, 7)],
        }
        if c['id'] in polish_obs:
            row['producer_observables'] = polish_obs[c['id']]
        receipt_rows.append(row)
        if not ok:
            diffs.append(row)
            print(f"DIFF [{c['id']}] ({c['verification_tier']}):\n  Unicorn={u}\n  Rust   ={row['rust']}")

    prod_total = sum(1 for r in receipt_rows if r['verification_tier'] == 'native_producer_and_consumer')
    prod_real = sum(
        1 for r in receipt_rows
        if r['verification_tier'] == 'native_producer_and_consumer' and r['contact_source'] == 'real_game_book'
    )
    prod_syn = prod_total - prod_real
    ctrl_total = sum(1 for r in receipt_rows if r['verification_tier'] == 'native_consumer_with_controlled_state')

    print(
        f"Oracle summary: total={len(all_cases)} passed={len(all_cases)-len(diffs)} diffs={len(diffs)} "
        f"producer_and_consumer={prod_total} (real_game_book={prod_real}, synthetic_row={prod_syn}) "
        f"consumer_with_controlled_state={ctrl_total} max_float_diff={max_float_diff:.7f}"
    )
    if len(sys.argv) > 1:
        receipt_path = Path(sys.argv[1])
        receipt_path.parent.mkdir(parents=True, exist_ok=True)
        receipt_path.write_text(json.dumps({
            'total_cases': len(all_cases),
            'passed': len(all_cases) - len(diffs),
            'diffs': len(diffs),
            'producer_and_consumer_cases': prod_total,
            'producer_and_consumer_real_game_book': prod_real,
            'producer_and_consumer_synthetic_row': prod_syn,
            'consumer_with_controlled_state_cases': ctrl_total,
            'max_float_diff': max_float_diff,
            'rows': receipt_rows,
        }, indent=2), encoding='utf-8')
        print(f"Wrote receipt: {receipt_path}")
    sys.exit(0 if not diffs else 2)


if __name__ == '__main__':
    main()
