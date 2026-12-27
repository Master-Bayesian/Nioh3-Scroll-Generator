import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { crc32, deflateRawSync, inflateRawSync } from "node:zlib";
import { Ajv } from "ajv";
import schema from "../../../packages/contracts/loadout-package-v1.schema.json";
import { parseLoadoutPackage } from "../../workshop/loadout-model";
import {
  decodeShareCode, encodeLoadoutShareCode, encodeSingleItemShareCode, extractShareCode,
  ShareCodeError, singleItemToLoadoutPackage,
  type LoadoutPackageV1, type LoadoutRecordV1, type ShareCodeErrorCode, type SingleItemV1,
} from "../src/loadout-share-code";

const validate = new Ajv({ strictTypes: false }).compile<LoadoutPackageV1>(schema);
const canary = readFileSync(new URL("./loadout-canary.json", import.meta.url), "utf8");
const builds = ["3.0.2.0", "3.1.1.0"] as const;
const coverage: LoadoutPackageV1["coverage"] = [
  "unavailable_shortcuts", "unverified_history", "opaque_configuration",
  "partial_inventory", "reserved_data", "shortcut_counts_unavailable",
];

function recordAt(position: number, ordinal = position + 1): LoadoutRecordV1 {
  const base = {
    ref: ("r" + String(ordinal).padStart(2, "0")) as LoadoutRecordV1["ref"],
    item_id: 35001 + position,
    effects: Array.from({ length: 7 }, (_, i) => ({
      effect_id: 1600 + i + (i === 0 ? position : 0), value: 240 + i + (i === 2 ? position : 0),
      group: 65 + i, roll: 70 + i, category: i, role: i % 4,
      fixed: i === 0, star: i === 2, skill: i === 1, familiarity: i === 3,
    })) as LoadoutRecordV1["effects"],
    audit: { status: "unverified", evidence_kind: "snapshot",
      reason_codes: ["local_audit_required"] } as LoadoutRecordV1["audit"],
    coverage: ["unverified_history"] as LoadoutRecordV1["coverage"],
  };
  if (position === 10 || position === 21) {
    return { ...base, kind: "scroll", fields: {
      level: 200, rarity: 5, seed: 0xffac_0210 + position, revision: 3, playthrough: position === 10 ? null : 2,
      recommended_level: 199, completion_salt: 34500, transfer_count: 110, attempts: 4,
      finished: position === 10, mirror_rarity: 5,
    } };
  }
  return { ...base, kind: position >= 22 ? "soul_core" : "equipment", fields: {
    level: 200, rarity: 5, seed: 43124 + position, appearance_id: 5301 + position, quantity: 1,
    level_before_forge: 180, plus: 90, familiarity: 999, hell: position % 2 === 0,
    hell_skill: position % 2 === 0 ? 15000 : 0, enhanced_skill: 10000, set_bonus_plus: true,
  } };
}

function full(build: LoadoutPackageV1["build"], origin: LoadoutPackageV1["origin"], shared: boolean) {
  const pkg = parseLoadoutPackage(canary);
  pkg.build = build;
  pkg.origin = origin;
  pkg.coverage = [...coverage];
  pkg.character = { level: 321, attributes: [10, 20, 30, 40, 50, 60, 70] };
  for (const [i, style] of pkg.styles.entries()) {
    style.guardian_id = 0x8000_0001 + i;
    for (const [j, s] of style.shortcuts.entries()) {
      s.item_id = j % 3 ? 800 + j : null;
      s.count = i === 1 || j % 2 ? null : j;
    }
  }
  const slots = [...pkg.styles.flatMap(s => s.positions), ...pkg.cores];
  for (const [position, slot] of slots.entries()) {
    if (shared && (position === 11 || position === 19 || position === 21)) {
      slot.ref = slots[position - 11].ref;
    } else {
      const record = recordAt(position, pkg.records.length + 1);
      slot.ref = record.ref;
      pkg.records.push(record);
    }
  }
  pkg.configuration = {
    bindings: [0, 127, 128, 1800, 65535], controls: [[0, 0], [1, 65535]],
    skills: [[11, 12, 13], [21, 22, 23]], prestige: [[120, 1], [150, 4]],
    allocations: [0, 2147483648, 4294967295], benefits: [[0xffff_ffff, 65535], [5, 0]],
  };
  return pkg;
}

function assertPortable(pkg: LoadoutPackageV1) {
  assert.ok(validate(pkg), JSON.stringify(validate.errors));
  assert.deepEqual(parseLoadoutPackage(JSON.stringify(pkg)), pkg);
}

// Cross-check both the wrapper and the raw bytes with Node's independent zlib implementation.
function inspect(code: string) {
  const bytes = Buffer.from(code.split(":")[1], "base64url");
  assert.equal(bytes[0], 1);
  const stored = bytes.subarray(6);
  const raw = bytes[1] === 1 ? inflateRawSync(stored) : stored;
  assert.equal(bytes.readUInt32BE(2), crc32(raw));
  assert.equal(bytes[1], deflateRawSync(raw).length < raw.length ? 1 : 0);
  return { raw, compression: bytes[1] };
}

test("all 30 positions, both origins and builds, and cross-style references round-trip", async t => {
  for (const build of builds) {
    for (const origin of ["active", "shrine"] as const) {
      const shared = origin === "shrine";
      const pkg = full(build, origin, shared);
      assertPortable(pkg);
      assert.equal(pkg.records.length, shared ? 27 : 30);
      const code = await encodeLoadoutShareCode(pkg);
      assert.match(code, /^N3L2:[A-Za-z0-9_-]+:END$/);
      const previous = await encodeLoadoutShareCode(pkg,"legacy");
      assert.match(previous, /^N3L1-START:[A-Za-z0-9_-]+:N3L1-END$/);
      assert.ok(code.length < previous.length);
      assert.deepEqual(await decodeShareCode(previous), {kind:"loadout",package:pkg});
      t.diagnostic(build + " " + origin + " (" + pkg.records.length + " records): " + code.length + " chars");
      assert.ok(code.length < 1200);
      assert.equal(inspect(previous).compression, 1);
      assert.deepEqual(await decodeShareCode(code), { kind: "loadout", package: pkg });
    }
  }
});

test("all single-item targets retain the original reference and wrap into exactly one r01 slot", async t => {
  for (let position = 0; position < 30; position++) {
    const input: SingleItemV1 = { build: builds[position % 2], position, record: recordAt(position, 30) };
    const code = await encodeSingleItemShareCode(input);
    assert.match(code, /^N3I2:[A-Za-z0-9_-]+:END$/);
    const previous = await encodeSingleItemShareCode(input,"legacy");
    assert.match(previous, /^N3I1-START:[A-Za-z0-9_-]+:N3I1-END$/);
    assert.ok(code.length < previous.length);
    assert.deepEqual(await decodeShareCode(previous), {kind:"item",...input});
    if ([0, 10, 21, 22].includes(position)) t.diagnostic(input.record.kind + " #" + position + ": " + code.length + " chars");
    assert.ok(code.length < 140, "slot " + position + " took " + code.length + " chars");
    inspect(previous);
    const decoded = await decodeShareCode(code);
    assert.deepEqual(decoded, { kind: "item", ...input });
    assert.equal(decoded.kind, "item");
    const pkg = singleItemToLoadoutPackage(decoded);
    assertPortable(pkg);
    assert.equal(pkg.build, input.build);
    assert.equal(decoded.record.ref, "r30");
    assert.deepEqual(pkg.records, [{ ...input.record, ref: "r01" }]);
    assert.deepEqual([...pkg.styles.flatMap(s => s.positions), ...pkg.cores].map(s => s.ref),
      Array.from({ length: 30 }, (_, i) => i === position ? "r01" : null));
  }
});

test("sparse effects, nulls, unsigned limits and maximum configuration sizes survive", async () => {
  const pkg = full("3.1.1.0", "shrine", false);
  const max = 0xffff_ffff;
  pkg.character = { level: max, attributes: [0, 1, 127, 128, 65535, 0x8000_0000, max] };
  pkg.styles[0].shortcuts[0] = { item_id: 65535, count: 65535 };
  pkg.styles[1].shortcuts[0] = { item_id: 0, count: 0 };
  const gear = pkg.records[0];
  assert.equal(gear.kind, "equipment");
  gear.item_id = 65535;
  gear.coverage = [...coverage].reverse();
  gear.fields = {
    level: 65535, rarity: 255, seed: 65535, appearance_id: 65535, quantity: 65535, level_before_forge: 65535,
    plus: 65535, familiarity: max, hell: false, hell_skill: 65535, enhanced_skill: 65535, set_bonus_plus: false,
  };
  const scroll = pkg.records[10];
  assert.equal(scroll.kind, "scroll");
  scroll.fields = {
    level: 65535, rarity: 255, seed: max, revision: 255, playthrough: 255, recommended_level: 65535,
    completion_salt: 65535, transfer_count: max, attempts: 255, finished: true, mirror_rarity: 255,
  };
  gear.effects.fill(null);
  gear.effects[6] = {
    effect_id: max - 1, value: max, group: 65535, roll: 255, category: 63, role: 3,
    fixed: true, star: true, skill: true, familiarity: true,
  };
  scroll.effects.fill(null);
  scroll.coverage = ["reserved_data", "reserved_data"];
  let n = 7;
  const next = () => (n = (Math.imul(n, 1664525) + 1013904223) >>> 0) >>> 16;
  pkg.configuration = {
    bindings: Array.from({ length: 5894 }, next), controls: Array.from({ length: 27 }, () => [next(), next()]),
    skills: Array.from({ length: 2000 }, () => [next(), next(), next()]),
    prestige: Array.from({ length: 200 }, () => [next(), next()]),
    allocations: Array(10).fill(max), benefits: Array.from({ length: 4 }, () => [max, max]),
  };
  assertPortable(pkg);
  const code = await encodeLoadoutShareCode(pkg);
  assert.ok(code.length <= 64 * 1024);
  assert.deepEqual(await decodeShareCode(code), { kind: "loadout", package: pkg });
  for (const position of [0, 10]) {
    const input = { build: pkg.build, position, record: pkg.records[position] };
    assert.deepEqual(await decodeShareCode(await encodeSingleItemShareCode(input)), { kind: "item", ...input });
  }
});

test("all 128 effect masks preserve flag alignment across successive records", async () => {
  const pkg = full(builds[0], "active", false);
  for (let start = 0; start < 128; start += pkg.records.length) {
    for (const [i, record] of pkg.records.entries()) {
      const mask = (start + i) & 127;
      record.effects = recordAt(i).effects;
      record.coverage = coverage.slice(0, mask % 7);
      for (const [slot, effect] of record.effects.entries()) {
        if (!(mask & (1 << slot))) record.effects[slot] = null;
        else if (effect) {
          effect.fixed = !!(mask & 1);
          effect.star = !!(mask & 2);
          effect.skill = !!(mask & 4);
          effect.familiarity = !!(mask & 8);
          effect.value = [0, 127, 128, 16384, 2097152, 268435456, 0xffff_ffff][slot];
        }
      }
    }
    assert.deepEqual(await decodeShareCode(await encodeLoadoutShareCode(pkg)), { kind: "loadout", package: pkg });
  }
});

test("chat punctuation and whitespace are removed from exactly one frame", async () => {
  const pkg = parseLoadoutPackage(canary);
  const code = await encodeLoadoutShareCode(pkg);
  const [start, body, end] = code.split(":");
  const wrapped = "推荐这套！ (copy: “" + start + ":\n" + body.match(/.{1,9}/g)!.join("\r\n\t　") + " :" + end + "”)。";
  assert.equal(extractShareCode(wrapped), code);
  assert.deepEqual(await decodeShareCode(wrapped), { kind: "loadout", package: pkg });
});

function hasCode(code: ShareCodeErrorCode) {
  return (error: unknown) => error instanceof ShareCodeError && error.code === code;
}

function wire(raw: Buffer, compression = 0, version = 1, stored = compression === 1 ? deflateRawSync(raw) : raw) {
  const header = Buffer.alloc(6);
  header[0] = version;
  header[1] = compression;
  header.writeUInt32BE(crc32(raw), 2);
  return "N3I1-START:" + Buffer.concat([header, stored]).toString("base64url") + ":N3I1-END";
}

// Minimal V1 item: kind bit 1, first build/slot/ref, item ID 1, seven absent effects, zero fields.
const minimal = Buffer.from("0100000100000000000000000000000000", "hex");

test("independent V1 raw vector and compressed variant decode to the same item", async () => {
  const raw = await decodeShareCode(wire(minimal));
  assert.equal(raw.kind, "item");
  assert.equal(raw.build, "3.0.2.0");
  assert.equal(raw.position, 0);
  assert.equal(raw.record.item_id, 1);
  assert.equal(raw.record.ref, "r01");
  assert.equal(raw.record.kind, "equipment");
  assert.deepEqual(raw.record.effects, Array(7).fill(null));
  assert.deepEqual(await decodeShareCode(wire(minimal, 1)), raw);
  assert.deepEqual(inspect(await encodeSingleItemShareCode(raw,"legacy")).raw, minimal);
  const dense = await encodeSingleItemShareCode({ build: builds[0], position: 0, record: recordAt(0) },"legacy");
  assert.equal(inspect(dense).compression, 0);
});

test("V1 codes remain readable when the encoder changes", async () => {
  const loadoutCode = "N3L1-START:AQHnL8jdY5jd8vASEwMNgQOIANsCAA:N3L1-END";
  const scrollCode = "N3I1-START:AQApmFXTKfaIw8oM8AFBRgAxwQzxAUJHiArCDPwBQ0jKwwzzAURJYUzEDPQBRUoAi8UM9QFGS6DGDPYBR0whhMgBBf-sAhoDAMcBxI0CbgQBBQ:N3I1-END";
  assert.deepEqual(await decodeShareCode(loadoutCode), { kind: "loadout", package: parseLoadoutPackage(canary) });
  assert.deepEqual(await decodeShareCode(scrollCode), { kind: "item", build: builds[0], position: 10, record: recordAt(10, 30) });
  // Pin the complete 30-record body independently of the compressor's byte choices.
  const code = await encodeLoadoutShareCode(full(builds[0], "active", false),"legacy");
  assert.equal(crc32(inspect(code).raw), 0x4bc3_ef0e);
});

test("missing, reversed, duplicate, mixed and future markers are distinguished", async () => {
  const code = wire(minimal);
  await assert.rejects(decodeShareCode(code.split(":N3I1-END")[0]), hasCode("MISSING_END_MARKER"));
  await assert.rejects(decodeShareCode(code.slice(11)), hasCode("MISSING_START_MARKER"));
  await assert.rejects(decodeShareCode("no code"), hasCode("MISSING_START_MARKER"));
  for (const text of [code.replace("N3I1-END", "N3L1-END"), code + code, "N3L1-START:" + code,
    code + ":N3I1-END", ":N3I1-END ... N3I1-START:abcd", code + code.replaceAll("N3I1", "N3L1")]) {
    await assert.rejects(decodeShareCode(text), hasCode("MIXED_MARKERS"));
  }
  await assert.rejects(decodeShareCode(code.replaceAll("N3I1", "N3I2")), hasCode("UNSUPPORTED_VERSION"));
  await assert.rejects(decodeShareCode(wire(minimal, 0, 2)), hasCode("UNSUPPORTED_VERSION"));
});

test("noncanonical Base64URL, short headers, invalid flags and a one-character edit are rejected", async () => {
  for (const body of ["", "A", "AQ", "/bc+", "aa==", "bad!", "AAAAAAAAAB"]) {
    await assert.rejects(decodeShareCode("N3I1-START:" + body + ":N3I1-END"), hasCode("INVALID_ENCODING"));
  }
  await assert.rejects(decodeShareCode(wire(minimal, 2)), hasCode("INVALID_ENCODING"));
  const code = wire(minimal);
  const i = code.indexOf(":") + 1 + 8; // First body character, after the six-byte header.
  const flipped = code.slice(0, i) + (code[i] === "A" ? "B" : "A") + code.slice(i + 1);
  await assert.rejects(decodeShareCode(flipped), hasCode("CHECKSUM_MISMATCH"));
});

test("truncation, trailing data, invalid positions, kinds and reserved bits fail even with fresh CRC32", async () => {
  for (let end = 0; end < minimal.length; end++) {
    await assert.rejects(decodeShareCode(wire(minimal.subarray(0, end))), hasCode("INVALID_PAYLOAD"));
  }
  for (const [offset, value] of [[0, 1 | (30 << 2)], [0, 1 | (10 << 2)], [0, 0x81], [1, 3], [1, 1], [3, 0]]) {
    const bad = Buffer.from(minimal);
    bad[offset] = value;
    await assert.rejects(decodeShareCode(wire(bad)), hasCode("INVALID_PAYLOAD"));
  }
  await assert.rejects(decodeShareCode(wire(Buffer.concat([minimal, Buffer.of(0)]))), hasCode("INVALID_PAYLOAD"));
  await assert.rejects(decodeShareCode(wire(minimal).replaceAll("N3I1", "N3L1")), hasCode("INVALID_PAYLOAD"));
});

test("encoding and wrapping reject incompatible positions, invalid numbers and nonportable fields", async () => {
  for (const position of [-1, 0.5, 10, 21, 22, 29, 30, NaN]) {
    const input = { build: builds[0], position, record: recordAt(0) };
    await assert.rejects(encodeSingleItemShareCode(input), hasCode("INVALID_PAYLOAD"));
    assert.throws(() => singleItemToLoadoutPackage(input), hasCode("INVALID_PAYLOAD"));
  }
  for (const change of [
    (pkg: LoadoutPackageV1) => { pkg.records[0].effects[0]!.effect_id = 0xffff_ffff; },
    (pkg: LoadoutPackageV1) => { pkg.records[1].effects[1]!.category = 64; },
    (pkg: LoadoutPackageV1) => { pkg.records[0].fields.rarity = 256; },
    (pkg: LoadoutPackageV1) => { pkg.styles[0].positions[10].ref = "r01"; },
    (pkg: LoadoutPackageV1) => { pkg.records[1].ref = "r01"; },
    (pkg: LoadoutPackageV1) => { pkg.records[0].effects.pop(); },
    (pkg: LoadoutPackageV1) => { pkg.styles[0].positions.reverse(); },
    (pkg: LoadoutPackageV1) => { pkg.styles.reverse(); },
    (pkg: LoadoutPackageV1) => { Object.assign(pkg.cores[0], { polarity: "yin" }); },
    (pkg: LoadoutPackageV1) => { pkg.configuration.bindings = Array(5895).fill(1); },
    (pkg: LoadoutPackageV1) => { Object.assign(pkg.records[0], { serial: "private" }); },
    (pkg: LoadoutPackageV1) => { Object.assign(pkg.records[0].audit, { status: "verified" }); },
  ]) {
    const pkg = full(builds[1], "active", false);
    change(pkg);
    await assert.rejects(encodeLoadoutShareCode(pkg), hasCode("INVALID_PAYLOAD"));
  }
});

test("V2 vectors bind flags and reject truncation, duplicate frames and kind changes", async () => {
  const load = "N3L2:AgEl6iPZY5jd8vASEwMNgQOIANsCAA:END";
  const single = "N3I2:AgJ5lB41KfvDiP-IIAMAgISQoQKBj-efp6-3VwQBqKpipKoKUFUkJwMEASIUGQrWEGD9H8BjmNhQNyBYAA:END";
  assert.deepEqual(await decodeShareCode(load), {kind:"loadout",package:parseLoadoutPackage(canary)});
  assert.deepEqual(await decodeShareCode(single), {kind:"item",build:builds[0],position:10,record:recordAt(10,30)});
  await assert.rejects(decodeShareCode("N3E1-AQrIAcgBAQUABwAAAAAAAAAAAAAAAAAADj4"),hasCode("EQUIPMENT_CODE"));
  assert.equal(extractShareCode("Tag:ENDGAME "+wire(minimal)),wire(minimal));
  assert.equal(extractShareCode("Tag:ENDGAME "+single),single);
  const buf = Buffer.from(single.split(":")[1],"base64url");
  assert.equal(buf[0],2);
  assert.equal(buf[1],2);
  const raw = buf.subarray(6);
  assert.equal(buf.readUInt32BE(2),crc32(Buffer.concat([buf.subarray(0,2),raw])));
  const withBytes = (b:Buffer) => "N3I2:"+b.toString("base64url")+":END";
  function tagged(raw:Buffer){
    const header = Buffer.from(buf.subarray(0,6));
    header.writeUInt32BE(crc32(Buffer.concat([header.subarray(0,2),raw])),2);
    return withBytes(Buffer.concat([header,raw]));
  }
  for (let size = 0; size < raw.length; size++)
    await assert.rejects(decodeShareCode(tagged(raw.subarray(0,size))),hasCode("INVALID_PAYLOAD"));
  await assert.rejects(decodeShareCode(tagged(Buffer.concat([raw,Buffer.of(0)]))),hasCode("INVALID_PAYLOAD"));
  for (const bad of [single + single, load + wire(minimal), wire(minimal) + load,
    single + ":END", "N3I1-START:" + load, single.replace(":END",":N3I1-END")])
    await assert.rejects(decodeShareCode(bad),hasCode("MIXED_MARKERS"));
  await assert.rejects(decodeShareCode(single.slice(0,-4)),hasCode("MISSING_END_MARKER"));
  await assert.rejects(decodeShareCode(single.replace("N3I2","N3L2")),hasCode("INVALID_PAYLOAD"));
  await assert.rejects(decodeShareCode(single.replace("N3I2","N3I3")),hasCode("UNSUPPORTED_VERSION"));
  buf[1] = 0;
  await assert.rejects(decodeShareCode(withBytes(buf)),hasCode("CHECKSUM_MISMATCH"));
  buf[1] = 4;
  await assert.rejects(decodeShareCode(withBytes(buf)),hasCode("INVALID_ENCODING"));
});

test("a full configuration retains sparse bindings, ordered skills and shared slots", async () => {
  const pkg = full("3.1.1.0","active",true);
  pkg.configuration = {
    bindings:Array.from({length:5894},(_,i) => i%27 === 0 ? (i*53)%65536 : 0),
    controls:Array.from({length:27},(_,i) => [i,i%6]),
    skills:Array.from({length:875},(_,i) => [101+i*7,i%4,i%3]),
    prestige:Array.from({length:70},(_,i) => [1400+i,1+i%13]),
    allocations:Array.from({length:10},(_,i) => i*100),
    benefits:[[0,0],[4,2],[5,7],[0xffffffff,0xffff]],
  };
  const compact = await encodeLoadoutShareCode(pkg);
  const previous = await encodeLoadoutShareCode(pkg,"legacy");
  assert.ok(compact.length < previous.length * 0.8, compact.length+" vs "+previous.length);
  for(const code of [compact,previous]) assert.deepEqual(await decodeShareCode(code),{kind:"loadout",package:pkg});
});

test("input and streamed output have separate limits, including malformed and oversized deflate", async () => {
  const exact = wire(minimal).padStart(64 * 1024);
  assert.equal((await decodeShareCode(exact)).kind, "item");
  await assert.rejects(decodeShareCode(" " + exact), hasCode("INVALID_ENCODING"));
  await assert.rejects(decodeShareCode("界".repeat(22000) + wire(minimal)), hasCode("INVALID_ENCODING"));
  await assert.rejects(decodeShareCode("N3I1-START:" + "A".repeat(65537) + ":N3I1-END"), hasCode("INVALID_ENCODING"));
  await assert.rejects(decodeShareCode(wire(minimal, 1, 1, Buffer.of(7))), hasCode("DECOMPRESS_FAILED"));
  const limit = 256 * 1024;
  await assert.rejects(decodeShareCode(wire(Buffer.alloc(limit), 1)), hasCode("INVALID_PAYLOAD"));
  await assert.rejects(decodeShareCode(wire(Buffer.alloc(limit + 1), 1)), hasCode("DECOMPRESS_FAILED"));
});
