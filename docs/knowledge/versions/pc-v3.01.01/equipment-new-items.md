# Equipment in New Items on PC 3.1.1.0

Scope is the Steam executable identified in [the profile](README.md) and fresh live equipment additions. This change leaves game options, menu memory, generation, inventory indexes and the native insertion entry point alone. Existing saves, scrolls, Soul Cores and older plans keep their original behavior.

## Evidence

All addresses below are image-relative. The evidence consists of focused REA decompilation, matching instruction boundaries and bounded replay on synthetic inputs. The independent menu label lookup used archive 17, members 866, 882 and 321, key `03CCB296`. The labels are 新道具, NEW ITEMS and 新しいアイテム.

| Boundary | Observation | Consequence |
| --- | --- | --- |
| Builder `3476C8`, initializer `348948` at `34899E` | The source starts with mask `0x02` in byte `+0x18`. | Checking a preview alone cannot establish final membership. |
| Held insertion `582294`, copy and order at `721B90` and `721BC8`, serial indexing at `71FEC0` | Studio still requests the game's native insertion. The admission bit `0x80` at `582EE4..582EF3` differs from the New Items bit. | Preserve the native grant and independently check the slot, acquisition order, serial, free-slot bytes and flags. |
| Held policy `582F1C..582F41`, comparison `3B7B04` and `3B7C3C` | On the equipment classes 1 through 3 (installed template byte `+0x182`), a settings byte at `+0x5F` can clear the mark. Mode 0 keeps it, 2 clears it, 1 consults the comparison. | An otherwise correct insertion could fail Studio's old flags comparison. The player's actual setting is unknown. |
| Inventory open `212D870`, labels `20E20D0`, table `3F015E0` row 3 | The menu builds the collection in `20E3B64` when opened. `20E3BC8` requires an occupied record and `+0x18 & 2`. It captures the serial at `+0x28` and slot. | An already open list may still reflect its earlier snapshot. Close the inventory before adding and reopen it afterward. |
| Tab `20E2974`, helpers `20F0C48` and `20F0D10` | The tab resolves the captured identities in their container. | Never fabricate an index entry or modify a cached menu vector. |

The offline controls cover 24 policy combinations, five comparisons, and ten membership cases. The policy replay supplies the comparison result at one call boundary. This does not settle a particular player's setting, actual display after reopening, or persistence after saving.

## Writer behavior

Only a newly prepared supported equipment plan binds `mark_on_insertion_v1`. The installed catalog supplies the class. The service checks the reviewed preview against the actual dispatch serial, lifetime and inventory owner. The original full-slot comparator still decides all fields outside the one identified difference. If the mark is missing in both the native acknowledgement and the identical immediate readback, the sole dispatch caller may restore it once after any verified skill edit. Only the changed byte is written through the existing equipment edit. Both its preimage and complete readback must agree. The receipt digest uses the slot's verified bytes in the captured inventory image.

A verified marker yields `present`. A cleared mark observed after viewing or on recovery yields `absent` and is left alone. A failed correction returns `dispatched_unverified` and `unconfirmed`. If the initial insertion reply is lost, a matching receipt replaces the transport error. Uncertain results never submit another insertion. See the [state model](../../../../spec/equipment_add_enhanced_skill/README.md).

## Repeatable checks

- Run the runtime library tests matching `new_item` and the protected PC3 response test. These include a change to each of the 1,920 record bits, a synthetic owner switch and restart from a durable receipt.
- Run `apps/workshop/verify-live-equipment-add.mjs` with a disposable output directory for all three locales, including a dropped response.
- A player session would need to confirm the New Items tab after closing and reopening the inventory. The synthetic tests and private UI runs cannot establish that outcome.
