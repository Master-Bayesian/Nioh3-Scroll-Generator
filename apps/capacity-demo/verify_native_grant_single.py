"""Single-target Unzen chest (0x8A2F16) native grant verifier for Nioh 3 3.0.2.0.

Default mode (`--dry-run`) is strictly read-only.
Execution (`--execute --confirm-backup`) performs a single thread-suspended 5-byte
call patch at 0x25FFF8 -> trampoline, runs BuildItem + AddItem + OrMaskA once on the
native pickup queue thread, restores the original 5 bytes under thread suspension,
and verifies inventory + reward mask readback.
"""
import argparse
import ctypes
import ctypes.wintypes as wt
import struct
import sys
import time

from live_bridge import _LiveSession

TARGET = 0x8A2F16
TARGET_ITEM = 0x133D
TARGET_COUNT = 1
TARGET_MASK_A = 0x100

SITES = {
    "BuildItem": 0x34694C, "AddItem": 0x582204, "OrMaskA": 0xAE3D78,
    "FindNode": 0x262434, "DrainPickupQueue": 0x1390B80, "Call": 0x25FFF8,
}

HEADS = {
    "FindNode": "4c8bd949b925232284e49cf2cb4533d2",
    "BuildItem": "48895c240848896c2410488974241857",
    "AddItem": "40555356574154415541564157488dac",
    "OrMaskA": "488bc448895808488970188950105748",
    "DrainPickupQueue": "4053574883ec380f29742420488bf90f",
}

MEM_COMMIT = 0x1000
MEM_RESERVE = 0x2000
MEM_RELEASE = 0x8000
PAGE_EXECUTE_READWRITE = 0x40
TH32CS_SNAPTHREAD = 0x00000004
THREAD_SUSPEND_RESUME = 0x0002
THREAD_GET_CONTEXT = 0x0008
CONTEXT_CONTROL = 0x00100001


class THREADENTRY32(ctypes.Structure):
    _fields_ = [
        ("dwSize", wt.DWORD),
        ("cntUsage", wt.DWORD),
        ("th32ThreadID", wt.DWORD),
        ("th32OwnerProcessID", wt.DWORD),
        ("tpBasePri", wt.LONG),
        ("tpDeltaPri", wt.LONG),
        ("dwFlags", wt.DWORD),
    ]


class _X64ContextMinimal(ctypes.Structure):
    _fields_ = [
        ("P1Home", ctypes.c_uint64), ("P2Home", ctypes.c_uint64), ("P3Home", ctypes.c_uint64),
        ("P4Home", ctypes.c_uint64), ("P5Home", ctypes.c_uint64), ("P6Home", ctypes.c_uint64),
        ("ContextFlags", wt.DWORD), ("MxCsr", wt.DWORD),
        ("SegCs", wt.WORD), ("SegDs", wt.WORD), ("SegEs", wt.WORD),
        ("SegFs", wt.WORD), ("SegGs", wt.WORD), ("SegSs", wt.WORD),
        ("EFlags", wt.DWORD),
        ("Dr0", ctypes.c_uint64), ("Dr1", ctypes.c_uint64), ("Dr2", ctypes.c_uint64),
        ("Dr3", ctypes.c_uint64), ("Dr6", ctypes.c_uint64), ("Dr7", ctypes.c_uint64),
        ("Rax", ctypes.c_uint64), ("Rcx", ctypes.c_uint64), ("Rdx", ctypes.c_uint64),
        ("Rbx", ctypes.c_uint64), ("Rsp", ctypes.c_uint64), ("Rbp", ctypes.c_uint64),
        ("Rsi", ctypes.c_uint64), ("Rdi", ctypes.c_uint64), ("R8", ctypes.c_uint64),
        ("R9", ctypes.c_uint64), ("R10", ctypes.c_uint64), ("R11", ctypes.c_uint64),
        ("R12", ctypes.c_uint64), ("R13", ctypes.c_uint64), ("R14", ctypes.c_uint64),
        ("R15", ctypes.c_uint64), ("Rip", ctypes.c_uint64),
        ("_pad", ctypes.c_ubyte * 1024),
    ]


def _setup_k32(k32):
    k32.VirtualAllocEx.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t, wt.DWORD, wt.DWORD]
    k32.VirtualAllocEx.restype = ctypes.c_void_p
    k32.VirtualFreeEx.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t, wt.DWORD]
    k32.VirtualFreeEx.restype = wt.BOOL
    k32.VirtualProtectEx.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t, wt.DWORD, ctypes.POINTER(wt.DWORD)]
    k32.VirtualProtectEx.restype = wt.BOOL
    k32.FlushInstructionCache.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t]
    k32.FlushInstructionCache.restype = wt.BOOL
    k32.CreateToolhelp32Snapshot.argtypes = [wt.DWORD, wt.DWORD]
    k32.CreateToolhelp32Snapshot.restype = ctypes.c_void_p
    k32.Thread32First.argtypes = [ctypes.c_void_p, ctypes.POINTER(THREADENTRY32)]
    k32.Thread32First.restype = wt.BOOL
    k32.Thread32Next.argtypes = [ctypes.c_void_p, ctypes.POINTER(THREADENTRY32)]
    k32.Thread32Next.restype = wt.BOOL
    k32.OpenThread.argtypes = [wt.DWORD, wt.BOOL, wt.DWORD]
    k32.OpenThread.restype = ctypes.c_void_p
    k32.SuspendThread.argtypes = [ctypes.c_void_p]
    k32.SuspendThread.restype = wt.DWORD
    k32.ResumeThread.argtypes = [ctypes.c_void_p]
    k32.ResumeThread.restype = wt.DWORD
    k32.GetThreadContext.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
    k32.GetThreadContext.restype = wt.BOOL


def _suspend_process_threads(k32, pid):
    snap = k32.CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)
    if not snap or snap == ctypes.c_void_p(-1).value:
        raise RuntimeError("CreateToolhelp32Snapshot failed")
    handles = []
    try:
        te = THREADENTRY32()
        te.dwSize = ctypes.sizeof(THREADENTRY32)
        if k32.Thread32First(snap, ctypes.byref(te)):
            while True:
                if te.th32OwnerProcessID == pid:
                    th = k32.OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT, False, te.th32ThreadID)
                    if th:
                        if k32.SuspendThread(th) != 0xFFFFFFFF:
                            handles.append(th)
                        else:
                            k32.CloseHandle(th)
                if not k32.Thread32Next(snap, ctypes.byref(te)):
                    break
    finally:
        k32.CloseHandle(snap)
    return handles


def _resume_process_threads(k32, handles):
    for th in handles:
        k32.ResumeThread(th)
        k32.CloseHandle(th)


def _any_thread_in_range(k32, handles, lo, hi):
    ctx = _X64ContextMinimal()
    for th in handles:
        ctx.ContextFlags = CONTEXT_CONTROL
        if k32.GetThreadContext(th, ctypes.byref(ctx)):
            if lo <= ctx.Rip < hi:
                return True
    return False


def _alloc_near(k32, handle, anchor, size=0x1000):
    # Search +-1.5GB around anchor in 64KB steps so E8 rel32 is guaranteed in range
    step = 0x10000
    for delta in range(step, 0x60000000, step):
        for candidate in (anchor - delta, anchor + delta):
            if candidate < 0x10000000:
                continue
            addr = k32.VirtualAllocEx(handle, ctypes.c_void_p(candidate), size, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE)
            if addr:
                rel = addr - (anchor + 5)
                if -0x7FFF0000 <= rel <= 0x7FFF0000:
                    return addr
                k32.VirtualFreeEx(handle, ctypes.c_void_p(addr), 0, MEM_RELEASE)
    raise RuntimeError("Could not allocate RWX trampoline within +-2GB of call site")


def _build_trampoline_code(data_addr, fn_drain, fn_build, fn_add, fn_ormask):
    """Assemble x64 trampoline called via 5-byte E8 at 0x25FFF8.

    Stack alignment: on entry RSP % 16 == 8.
    Push 4 regs (32B) + sub rsp, 0x48 (72B) => RSP % 16 == 0 before every call.
    [rsp+0x00..0x1F]: 32B shadow space
    [rsp+0x20]: 5th arg slot (0 for AddItem)
    [rsp+0x30..0x3F]: saved XMM1
    """
    code = bytearray()
    # Prologue
    code += b"\x53\x56\x57\x41\x54"                 # push rbx; push rsi; push rdi; push r12
    code += b"\x48\x83\xEC\x48"                     # sub rsp, 0x48
    code += b"\x48\x89\xCB"                         # mov rbx, rcx (save Q)
    code += b"\xF3\x0F\x7F\x4C\x24\x30"             # movdqu [rsp+0x30], xmm1 (save delta)

    # 1. Always call original DrainPickupQueue(Q, delta) first
    code += b"\x48\x89\xD9"                         # mov rcx, rbx
    code += b"\xF3\x0F\x6F\x4C\x24\x30"             # movdqu xmm1, [rsp+0x30]
    code += b"\x48\xB8" + struct.pack("<Q", fn_drain)
    code += b"\xFF\xD0"                             # call rax

    # 2. One-shot atomic guard: lock cmpxchg [r12], edx (0 -> 1)
    code += b"\x49\xBC" + struct.pack("<Q", data_addr)  # mov r12, data_addr
    code += b"\x31\xC0"                             # xor eax, eax
    code += b"\xBA\x01\x00\x00\x00"                 # mov edx, 1
    code += b"\xF0\x41\x0F\xB1\x14\x24"             # lock cmpxchg [r12], edx
    code += b"\x0F\x85"                             # jnz done (patched below)
    jnz_done_pos = len(code)
    code += b"\x00\x00\x00\x00"

    # 3. BuildItem(data+0x100, TARGET_ITEM, TARGET_COUNT)
    code += b"\x49\x8D\x8C\x24\x00\x01\x00\x00"     # lea rcx, [r12+0x100]
    code += b"\xBA" + struct.pack("<I", TARGET_ITEM)
    code += b"\x41\xB8" + struct.pack("<I", TARGET_COUNT)
    code += b"\x48\xB8" + struct.pack("<Q", fn_build)
    code += b"\xFF\xD0"                             # call rax

    # 4. AddItem(I, data+0x200, data+0x100, data+0x20, 0)
    code += b"\x49\x8B\x4C\x24\x10"                 # mov rcx, [r12+0x10] (I)
    code += b"\x49\x8D\x94\x24\x00\x02\x00\x00"     # lea rdx, [r12+0x200] (rem_item)
    code += b"\x4D\x8D\x84\x24\x00\x01\x00\x00"     # lea r8,  [r12+0x100] (out_item)
    code += b"\x4D\x8D\x4C\x24\x20"                 # lea r9,  [r12+0x20]  (&slot_out)
    code += b"\x48\xC7\x44\x24\x20\x00\x00\x00\x00" # mov qword ptr [rsp+0x20], 0
    code += b"\x48\xB8" + struct.pack("<Q", fn_add)
    code += b"\xFF\xD0"                             # call rax

    # 5. Check remaining quantity at rem_item+4 (u16): only OrMaskA if 0
    code += b"\x41\x0F\xB7\x84\x24\x04\x02\x00\x00" # movzx eax, word ptr [r12+0x204]
    code += b"\x85\xC0"                             # test eax, eax
    code += b"\x0F\x85"                             # jnz fail_rem
    jnz_fail_pos = len(code)
    code += b"\x00\x00\x00\x00"

    # 6. OrMaskA(W, TARGET, TARGET_MASK_A)
    code += b"\x49\x8B\x4C\x24\x08"                 # mov rcx, [r12+0x08] (W)
    code += b"\xBA" + struct.pack("<I", TARGET)
    code += b"\x41\xB8" + struct.pack("<I", TARGET_MASK_A)
    code += b"\x48\xB8" + struct.pack("<Q", fn_ormask)
    code += b"\xFF\xD0"                             # call rax

    # Mark state = 2 (success)
    code += b"\x41\xC7\x04\x24\x02\x00\x00\x00"     # mov dword ptr [r12], 2
    code += b"\xE9"                                 # jmp done
    jmp_done_pos = len(code)
    code += b"\x00\x00\x00\x00"

    # fail_rem: Mark state = 3
    fail_off = len(code)
    code += b"\x41\xC7\x04\x24\x03\x00\x00\x00"     # mov dword ptr [r12], 3

    # done:
    done_off = len(code)
    code += b"\x48\x83\xC4\x48"                     # add rsp, 0x48
    code += b"\x41\x5C\x5F\x5E\x5B"                 # pop r12; pop rdi; pop rsi; pop rbx
    code += b"\xC3"                                 # ret

    # Patch relative branches
    struct.pack_into("<i", code, jnz_done_pos, done_off - (jnz_done_pos + 4))
    struct.pack_into("<i", code, jnz_fail_pos, fail_off - (jnz_fail_pos + 4))
    struct.pack_into("<i", code, jmp_done_pos, done_off - (jmp_done_pos + 4))
    return bytes(code)


def execute_once(session, roots):
    wrapper, _manager, inventory, _data = roots
    k32 = session.k32
    _setup_k32(k32)

    call_site = session.base + SITES["Call"]
    orig_5 = session.rpm(call_site, 5)

    page = _alloc_near(k32, session.handle, call_site, 0x1000)
    data_addr = page + 0x400
    tramp_code = _build_trampoline_code(
        data_addr,
        session.base + SITES["DrainPickupQueue"],
        session.base + SITES["BuildItem"],
        session.base + SITES["AddItem"],
        session.base + SITES["OrMaskA"],
    )

    # Zero data region & populate W, I, slot_out=-1
    init_data = bytearray(0x400)
    struct.pack_into("<I", init_data, 0x00, 0)            # state = 0
    struct.pack_into("<Q", init_data, 0x08, wrapper)      # W
    struct.pack_into("<Q", init_data, 0x10, inventory)    # I
    struct.pack_into("<i", init_data, 0x20, -1)           # slot_out
    session.wpm(page, tramp_code)
    session.wpm(data_addr, bytes(init_data))
    k32.FlushInstructionCache(session.handle, ctypes.c_void_p(page), 0x1000)

    patch_5 = struct.pack("<Bi", 0xE8, page - (call_site + 5))
    old_prot = wt.DWORD(0)

    def _swap_5_bytes(new_bytes):
        threads = _suspend_process_threads(k32, session.pid)
        try:
            if not k32.VirtualProtectEx(session.handle, ctypes.c_void_p(call_site), 5, PAGE_EXECUTE_READWRITE, ctypes.byref(old_prot)):
                raise RuntimeError("VirtualProtectEx failed")
            session.wpm(call_site, new_bytes)
            k32.FlushInstructionCache(session.handle, ctypes.c_void_p(call_site), 5)
            tmp_prot = wt.DWORD(0)
            k32.VirtualProtectEx(session.handle, ctypes.c_void_p(call_site), 5, old_prot.value, ctypes.byref(tmp_prot))
        finally:
            _resume_process_threads(k32, threads)

    print(f"Allocated trampoline at {page:#x} (rel32={page - (call_site + 5):#x})")
    _swap_5_bytes(patch_5)
    state = 0
    try:
        deadline = time.time() + 3.0
        while time.time() < deadline:
            state = struct.unpack("<I", session.rpm(data_addr, 4))[0]
            if state in (2, 3):
                break
            time.sleep(0.02)
    finally:
        # Always restore original 5 bytes under thread suspension
        _swap_5_bytes(orig_5)
        # Ensure no thread RIP is inside trampoline before freeing
        safe_to_free = False
        for _ in range(20):
            time.sleep(0.02)
            threads = _suspend_process_threads(k32, session.pid)
            try:
                in_tramp = _any_thread_in_range(k32, threads, page, page + 0x400)
            finally:
                _resume_process_threads(k32, threads)
            if not in_tramp:
                safe_to_free = True
                break
        slot_out = struct.unpack("<i", session.rpm(data_addr + 0x20, 4))[0]
        rem_qty = struct.unpack("<H", session.rpm(data_addr + 0x204, 2))[0]
        if safe_to_free:
            k32.VirtualFreeEx(session.handle, ctypes.c_void_p(page), 0, MEM_RELEASE)
        print(f"Restored 0x25FFF8 | state={state} | slot_out={slot_out} | rem_qty={rem_qty} | freed={safe_to_free}")

    if state != 2:
        raise RuntimeError(f"Trampoline did not complete cleanly (state={state})")


def verify(session):
    for name, expected in HEADS.items():
        raw = session.rpm(session.base + SITES[name], 16)
        if raw != bytes.fromhex(expected):
            raise RuntimeError(f"{name} fingerprint mismatch: {raw.hex()}")
        print(f"PASS {name} {raw.hex()}")
    site = SITES["Call"]
    opcode, displacement = struct.unpack("<Bi", session.rpm(session.base + site, 5))
    if opcode != 0xE8 or site + 5 + displacement != SITES["DrainPickupQueue"]:
        raise RuntimeError("Unexpected direct call target")
    print("PASS Call -> DrainPickupQueue (6/6)")


def quantity(row):
    # Native count reader at RVA 0x715D54.
    flags = struct.unpack_from("<I", row, 0x18)[0]
    if flags & 0x800000:
        return 1
    return struct.unpack_from("<I" if flags & 0x200000 else "<H", row, 4)[0]


def snapshot(session):
    read = session.rpm

    def ptr(address):
        return struct.unpack("<Q", read(address, 8))[0]

    wrapper = ptr(session.base + 0x4EB50B8)
    manager = ptr(wrapper + 8)
    inventory = ptr(session.base + 0x4EB4DA0)
    data = ptr(inventory)
    if struct.unpack("<I", read(data + 0xE7738, 4))[0] != 1500:
        raise RuntimeError("Unexpected inventory size")
    serial = struct.unpack("<I", read(data + 8, 4))[0]
    bag = read(data + 0x927D8, 1500 * 0xE8)
    slots = []
    for offset in range(0, len(bag), 0xE8):
        if struct.unpack_from("<H", bag, offset)[0] == 0x133D:
            slots.append((offset // 0xE8, bag[offset:offset + 0x30]))
    head, count = struct.unpack("<QQ", read(manager + 0x250, 16))
    if not 1 <= count <= 100000:
        raise RuntimeError("Unexpected object count")
    links = read(head, 16)
    node, last = struct.unpack("<QQ", links)
    prev = head
    matches = []
    for _ in range(count):
        if node == head:
            raise RuntimeError("Early list termination")
        row = read(node, 0x40)
        nxt, back, key = struct.unpack_from("<QQI", row)
        if back != prev:
            raise RuntimeError("Broken object links")
        if key == TARGET:
            matches.append((node, row[16:]))
        prev, node = node, nxt
    if node != head or prev != last or links != read(head, 16) or len(matches) != 1:
        raise RuntimeError("Unstable list or ambiguous target")
    capacity = struct.unpack("<6I", read(ptr(session.base + 0x4EB50C0) + 0x5FF0, 24))
    return matches[0], capacity, (wrapper, manager, inventory, data), serial, slots


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--dry-run", action="store_true")
    mode.add_argument("--execute", action="store_true")
    parser.add_argument("--confirm-backup", action="store_true")
    args = parser.parse_args()
    if args.execute and not args.confirm_backup:
        parser.error('--execute requires --confirm-backup')

    writable = bool(args.execute)
    with _LiveSession(writable=writable) as session:
        print(f"{'EXECUTE' if writable else 'READ ONLY'} | PID {session.pid} | {session.version}")
        verify(session)
        result = snapshot(session)
        if result != snapshot(session):
            raise RuntimeError("Snapshots disagree")
        (address, data), capacity, roots, serial, slots = result
        print(" ".join(f"{name}={value:#x}" for name, value in zip("WMID", roots)))
        counts = [(index, quantity(row)) for index, row in slots]
        print(f"BEFORE 0x133D quantity={sum(n for _, n in counts)} slots={counts} serial [D+8]={serial}")
        mask, state, *masks = struct.unpack_from("<I8s8I", data, 4)
        print(f"BEFORE {TARGET:#x} N={address:#x} state={state.hex(' ')} global={mask:#010x}")
        for index, value in enumerate(masks):
            print(f"  A[{index}] N+{0x20 + index * 4:#x}={value:#010x} bit100={value & 0x100:#x}")
        print("BEFORE Capacity:", capacity)
        if any(state) or any(value & 0x100 for value in [mask, *masks]):
            raise RuntimeError("Target state or reward bit already set")
        print("PASS read-only target baseline")

        if writable:
            execute_once(session, roots)
            time.sleep(0.05)
            after = snapshot(session)
            (a_addr, a_data), a_cap, _a_roots, a_serial, a_slots = after
            a_counts = [(index, quantity(row)) for index, row in a_slots]
            a_mask, a_state, *a_masks = struct.unpack_from("<I8s8I", a_data, 4)
            print(f"AFTER  0x133D quantity={sum(n for _, n in a_counts)} slots={a_counts} serial [D+8]={a_serial}")
            print(f"AFTER  {TARGET:#x} N={a_addr:#x} state={a_state.hex(' ')} global={a_mask:#010x}")
            for index, value in enumerate(a_masks):
                if value & 0x100:
                    print(f"  SET A[{index}] N+{0x20 + index * 4:#x}={value:#010x} bit100={value & 0x100:#x}")
            print("AFTER  Capacity:", a_cap)

if __name__ == "__main__":
    try:
        main()
    except (OSError, RuntimeError) as error:
        print(f"FAIL CLOSED: {error}", file=sys.stderr)
        sys.exit(1)
