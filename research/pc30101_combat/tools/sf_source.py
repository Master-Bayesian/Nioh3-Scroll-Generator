"""Connect the nine tagged progression values to the source object and ordinary ceiling."""

from ignition import BALANCE, REN, WATER, enable, init, mount
from ignition_set import sources, wear
from lab import check, digest, p32, u32, write
from machine import HANDLE, PLAYER, STORE, Lab, f, q
from sf_capacity import capacity, support
from snapshot_wire import CURSOR, LIMIT, OUTPUT, prepare, split
from status_factory import permit, pointer

TAGS = (
    0x8BF08265,
    0x07F47DD4,
    0x41287A99,
    0x3D73EEDC,
    0x46266C1A,
    0x9F05DD8F,
    0x70CD5B25,
    0xF8E2709F,
    0xB1938014,
)


def fields(writer, values):
    writer.put(PLAYER + 0xDC, b"".join(map(p32, values)))
    writer.put(CURSOR, q(OUTPUT) + q(OUTPUT + LIMIT))
    writer.run(0x113869C, 0x113876B, r14=HANDLE, rsi=CURSOR)
    data = writer.peek(OUTPUT, pointer(writer, CURSOR) - OUTPUT)
    tags = split(data)
    check(tuple(tags) == TAGS and [tags[k] for k in TAGS] == list(map(p32, values)), "write")
    return [u32(tags[k]) for k in TAGS], digest(data)


def bind(vm):
    permit(vm, 0x71C6FC)
    vm.allow(0x319B65, 0x319B93, "nine source values from registered player")
    check(pointer(vm, HANDLE) == PLAYER, "registered player")
    return vm


def copy(vm, values):
    check(
        len(values) == 9 and all(type(n) is int and 0 <= n <= 0x7FFFFFFF for n in values),
        "fixture range",
    )
    raw = b"".join(map(p32, values))
    saved = vm.peek(PLAYER + 0xDC, 36)
    vm.put(PLAYER + 0xDC, raw)
    vm.put(STORE + 0x5884, b"\xb1" * 36)
    fence = [vm.peek(STORE + a, 4) for a in (0x5880, 0x58A8)]
    vm.run(0x319B65, 0x319B93, rsi=STORE, rdi=0, r13=1)
    check(vm.history.count(0x71C6FC) == 9, "ordinal loop")
    check(
        vm.peek(STORE + 0x5884, 36) == raw
        and fence == [vm.peek(STORE + a, 4) for a in (0x5880, 0x58A8)],
        "destination",
    )
    vm.put(PLAYER + 0xDC, saved)


def main():
    vm = bind(support(enable(init())))
    sources(vm)
    writer = Lab(vm.image, vm.ar)
    prepare(writer)
    writer.allow(0x113869C, 0x113876B, "player source progression fields")
    check(pointer(writer, HANDLE) == PLAYER, "writer root")
    rows = []
    for key in (WATER, REN):
        wear(vm, vm.scenes["entries"][key]["templates"][0]["hit"].split("/")[0])
        mount(vm, 1000.0, True)
        domain = [
            [0] * 9,
            *[[1180 * (i == j) for i in range(9)] for j in range(9)],
            list(range(237, 246)),
            [17, 1180, 42, 59, 18, 1001, 3, 22, 9],
        ]
        for values in domain:
            words, signature = fields(writer, values)
            copy(vm, words)
            vm.put(BALANCE, f(2500.0) + f(2500.0) + bytes(16))
            c = capacity(vm)
            check(
                c[-1] == 500.0 + values[1] and c[1] == values[1],
                "only second field affects this ceiling",
            )
            rows.append([key, values, signature, c])
    write(
        "sf-source.json",
        dict(
            scope="Paired tags and source ordinal copy in a synthetic player. Other progression contributions to unrelated stats are outside this check.",
            columns="selector words encoded_sha256 capacity".split(),
            fields=[
                [hex(tag), hex(0xDC + 4 * j), hex(0x5884 + 4 * j)] for j, tag in enumerate(TAGS)
            ],
            rows=rows,
        ),
    )
    write("sf-source-native.json", vm.receipt())
    write("sf-fields-native.json", writer.receipt())
    print("PASS", len(rows), rows[2])


if __name__ == "__main__":
    main()
