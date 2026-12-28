"""Keep native ailment entries independent of the visible status tree."""

from itertools import combinations

from lab import check, p32, u16, write
from machine import q
from scene_contact import init
from status_factory import permit, pointer
from target_status import CTX, TARGET, H, reset, setup

INDEX = TARGET + 0x34D0
HEAD = CTX + 0x5000
RECORDS = CTX + 0x6000
TYPES = (0, 1, 2, 22)


def install(vm):
    for k in (
        0x255478,
        0x2553D8,
        0x2552F0,
        0x254F20,
        0x1CB70F8,
        0x18889C,
        0x1892FC,
        0x189304,
        0x320A18,
        0xA581D0,
    ):
        permit(vm, k)
    vm.allow(0x254D98, 0x254DC7, "channel, corresponding status and count bit")
    vm.allow(0x254DF8, 0x254ECB, "channel-specific initializer on preallocated record")
    from resources import OPTION

    def opt(key):
        vm.run(0x6172AC, rcx=OPTION, rdx=key)
        return vm.xmm(0)

    vm.data_options = {
        n: opt(k)
        for n, k in zip(
            (6, 7, 12, 13, 14, 10, 11),
            (0xC9F1, 0xAA6C, 0xDAC2, 0x70BF, 0x178C, 0xF340, 0xD93E),
            strict=True,
        )
    }
    return vm


def materialize(vm, registry=INDEX, container=H):
    vm.put(registry + 0x10, q(container))
    vm.put(registry + 0x20, q(HEAD) + q(21))
    vm.put(HEAD, q(HEAD + 0x40) + q(HEAD + 0x40 * 21) + bytes(16))
    vm.entries = {}
    evidence = []
    for i in range(21):
        rec = RECORDS + i * 0x100
        node = HEAD + 0x40 * (i + 1)
        vm.put(
            node, q(HEAD if i == 20 else node + 0x40) + q(node - 0x40) + p32(i) + p32(0) + q(rec)
        )
        vm.put(rec, bytes(160))
        check(vm.run(0x2552F0, rcx=rec) == rec, "constructor")
        vm.run(0x254D98, 0x254DC7, rbp=i, r13=0)
        registers = {r: vm.reg_get(r) for r in ("rsi", "r14", "rdi")}
        regs = {"xmm" + str(n): v for n, v in vm.data_options.items()}
        vm.run(
            0x254DF8,
            0x254ECB,
            r15=registry,
            rbp=i,
            rbx=rec,
            r13=0,
            xmm8=30.0,
            xmm9=0.0,
            **registers,
            **regs,
        )
        channel = vm.val(rec + 0x54)
        label = u16(vm.peek(rec + 0x50, 2))
        flag = vm.peek(rec + 0x5C, 1)[0]
        check((channel == 0xFFFFFFFF) == (10 <= i <= 13), "reserved channels")
        check(
            channel not in vm.entries and flag == int(channel in TYPES),
            ("distinct channel and eligibility", i, channel, flag),
        )
        check(
            pointer(vm, rec + 0x48) == container and vm.run(0x320A18, rcx=rec) == TARGET,
            "channel owner",
        )
        if channel != 0xFFFFFFFF:
            vm.entries[channel] = rec
        evidence.append(
            [
                i,
                channel,
                hex(label),
                flag,
                *[vm.fp(rec + k) for k in (0x10, 0x14, 0x18, 0x38)],
                vm.val(rec + 0x84),
            ]
        )
    check(
        len(vm.entries) == 17 and vm.run(0x18889C, rcx=registry, rdx=0xFFFFFFFF) == vm.entries[0],
        "reserved lookup fallback",
    )
    for k, rec in vm.entries.items():
        check(vm.run(0x18889C, rcx=registry, rdx=k) == rec, "channel lookup")
    check(
        [u16(vm.peek(vm.entries[k] + 0x50, 2)) for k in (*TYPES, 9)]
        == [0x39, 0x22F, 0x226, 0xF9, 0x2E9],
        "element identity",
    )
    return evidence


def select(vm, active, state=1):
    for k, rec in vm.entries.items():
        vm.put(rec, p32(state if k in active else 0xFFFFFFFF))
    result = vm.run(0x1CB70F8, rcx=INDEX)
    check(result == sum(k in TYPES and state == 1 for k in active), "counted channels")
    return result


def main():
    vm = install(setup(init()))
    reset(vm)
    evidence = materialize(vm)
    print("channels", evidence[:6], flush=True)
    tests = []
    for state in (0xFFFFFFFF, 0, 1, 2):
        for j in range(7):
            for group in combinations((*TYPES, 3, 9), j):
                tests.append([state, group, select(vm, group, state)])
    check(select(vm, list(vm.entries)) == 4, "all channels active")
    print("accepted", vm.data_options, flush=True)
    write(
        "ailment-records.json",
        dict(
            scope="Original record constructor, type and field initialization, pool lookup and count. Storage and list linkage supplied. State inputs are controlled independently of presentation.",
            options=vm.data_options,
            columns="index type status counted threshold decrease active_decay delay slot".split(),
            entries=evidence,
            tests=tests,
        ),
    )
    write("ailment-records-native.json", vm.receipt())
    print("PASS", len(evidence), len(tests))


if __name__ == "__main__":
    main()
