"""Transport only established scalars from placement to a distinct synthetic hit receiver."""

from contact_chain import INCOMING, OTHER
from lab import check, digest, p32, u32, write
from machine import STATE, STORE, Lab, f, q
from packet_filters import TARGET
from spell_packet import SPELLS, assign, attack_row, bind, strike
from status_factory import pointer
from training_targets import TARGETS, create, placed

OWNER = 0x4C000000
TEMPLATE = 0x4C020000
CROSSES = ((146, 50), (34, 40))
VISITS = (*TARGETS, *CROSSES, (688, 34), (688, 35), (820, 16), (1186, 38))
FIELDS = ((0x18, 12), (0x24, 8), (0x1C8, 44), (0x218, 4), (0x21C, 2), (0x224, 672), (0x4C4, 24))


def extract(stage, loc, lv=0, grade=None):
    r = placed(stage, loc, lv, grade)
    desc = stage.templates[r["template"]]
    chunks = [(i, stage.peek(STATE + i, n)) for i, n in FIELDS]
    check(len(desc) == 924 and u32(desc, 0x64) == r["entity"], "placed descriptor")
    check(
        stage.peek(STATE + 0x1CC, 40) == desc[0xB0:0xD8]
        and stage.peek(STATE + 0x218, 4) == desc[0xD8:0xDC],
        "received profiles",
    )
    check(not r["events"], "unresolved site effects")
    r["profile"] = digest(b"".join(raw for _, raw in chunks))
    r["descriptor"] = digest(desc)
    r["grade"] = grade
    return r, desc, chunks


def receive(vm, profile, health=None, ki=None, defense=None, keep_actor=True):
    r, desc, fields = profile
    vm.buffer(OWNER, 0x30000)
    if not hasattr(vm, "receiver_base"):
        vm.receiver_base = vm.peek(TARGET + 0x2DC0, 0x1000)
    vm.put(OWNER, bytes(0x10000))
    vm.put(OWNER + 0x2DC0, vm.receiver_base)
    vm.put(OWNER + 0x3120, q(OWNER))
    vm.put(OWNER, q(TARGET))
    vm.put(OWNER + 0x18, q(TEMPLATE))
    vm.put(OWNER + 0x20, p32(r["group"]) + p32(r["role"]))
    vm.put(OWNER + 0x34, p32(r["resolved"]))
    vm.put(OWNER + 0x40, q(OWNER))
    vm.put(OWNER + 0xA0, q(OWNER))
    hp, maximum = r["limits"]
    vm.put(OWNER + 0x50, q(hp) + q(hp if health is None else health))
    vm.put(OWNER + 0x70, f(1))
    vm.put(OWNER + 0xAC, f(maximum if ki is None else ki) + f(maximum) + f(maximum))
    vm.put(OWNER + 0x2D90, q(INCOMING))
    vm.put(OWNER + 0x378C, b"".join(f(x) for x in r["scale"]))
    vm.put(TARGET + 0x3A0, q(OWNER))
    vm.put(TARGET + 0xE8, q(TEMPLATE))
    vm.put(TEMPLATE, desc)
    vm.put(TARGET + 0xAB94, p32(0xFFFFFFFF))
    if not keep_actor:
        vm.put(TARGET, p32((r["entity"] << 4) & 0xFFFFFFFF))
    vm.put(INCOMING + 8, q(OWNER))
    for pos, b in fields:
        vm.put(INCOMING + pos, b)
    if defense is not None:
        vm.put(INCOMING + 0x1C8, p32(defense))
    vm.put(OWNER + 0x25A8, vm.peek(INCOMING, 0x7E8))
    check(
        pointer(vm, INCOMING + 0x7C0) == OTHER and pointer(vm, INCOMING + 0x7D8) == STORE + 0x8000,
        "neutral bank and store",
    )
    check(
        pointer(vm, OWNER + 0x2D90) == INCOMING
        and pointer(vm, TARGET + 0x3A0) == OWNER
        and vm.val(OWNER + 0x48) == 0,
        "owner graph",
    )
    check(
        vm.fp(OWNER + 0xB0) == maximum
        and vm.val(INCOMING + 0x1C8) == (r["base"][3] if defense is None else defense),
        "inputs",
    )


def main():
    stage = create()
    vm = Lab()
    bind(vm)
    assign(vm, [])
    out = []
    for loc in VISITS:
        b = extract(stage, loc, 565 if loc in TARGETS else 0)
        receive(vm, b)
        r = b[0]
        entries = []
        for p, i, k in SPELLS[:4]:
            v = strike(vm, p, i, attack_row(vm, k))
            check(v["code"] == 2, "resolved")
            entries.append([k, v["element"], v["raw"], v["hit"]])
        print(
            loc,
            r["base"],
            r["panel"],
            [[x[3][2], int(x[3][3]), round(x[3][5], 2)] for x in entries],
            flush=True,
        )
        out.append([r, entries])
    write(
        "received.json",
        dict(
            scope="Scalar transfer into the controlled one-contact fixture. No collision, status duration, interruption or live context.",
            rows=out,
        ),
    )
    write("received-native.json", vm.receipt())


if __name__ == "__main__":
    main()
