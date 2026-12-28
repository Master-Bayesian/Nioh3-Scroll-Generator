"""Focused checks to establish the inputs and branch scopes of the larger sweeps."""

from lab import p32
from machine import BANK, CURVE, LINE, PLAYER, RANK, SCRATCH, STATE, STORE, Lab, q

g = Lab()
a = g.ar
print("ready")
for manual in (0, 1000, 14999, 15000, 21000, 30000, 60000):
    g.put(RANK + 0x21220, p32(13))
    g.put(RANK + 0x21380, p32(13))
    g.put(RANK + 0x21390, q(manual))
    print(
        manual,
        g.run(0x24919D8, rcx=manual),
        g.run(0x2491D94, rcx=13, rdx=0),
        g.run(0x2491D94, rcx=13, rdx=1),
    )
g.put(PLAYER + 0x63B0, p32(0xF2CA) + p32(11) + q(0))
slot = STORE + 0x35D4
g.run(0x319369, 0x3193AD, rsi=STORE, rdi=0, frame={0x30: p32(0)})
print("clan", g.peek(slot, 12).hex(), g.val(slot + 0xC00))
g.run(0x317F58, rcx=STORE, rdx=0, r8=0xF2CA, r9=2)
print("merge", g.peek(slot, 12).hex(), g.val(slot + 0xC00))
g.tracking = True
g.put(BANK + 0x2FC, p32(0xFFFFFFFF))
g.run(0x317719, 0x31775C, r15=STATE, r14=0)
print("list", g.watch)
for k in [0xF2CA, 0x8A17, 0xE890, 0xE9B1, 0x4FEB, 0x38BA, 236, 23758]:
    g.run(0x6FDB28, rcx=STATE, rdx=k, r8=11)
    print(hex(k), [(z, hex(o), s, v, hex(ip)) for z, o, s, v, ip in g.watch])
g.run(0x716BE4, rcx=CURVE, rdx=0xB554, r8=10, r9=11)
print("curve", g.xmm())
g.run(0x6FD6F8, rcx=LINE, rdx=0x7982, r8=9200)
print("line", g.xmm())
g.run(0x25078D4, rcx=SCRATCH)
print("hell", g.xmm())
print("done")
