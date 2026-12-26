import type { LoadoutBuild, LoadoutV1, LocalId, RecordV1 } from "../../../packages/contracts/loadout";

export type LoadoutPackageV1 = LoadoutV1;
export type LoadoutRecordV1 = RecordV1;
export type SingleItemV1 = {
  build: LoadoutBuild;
  /** Flat index in contract order: Samurai 0..10, Ninja 11..21, cores 22..29. */
  position: number;
  record: LoadoutRecordV1;
};
export type DecodedShareCode =
  | { kind: "loadout"; package: LoadoutPackageV1 }
  | ({ kind: "item" } & SingleItemV1);

export type ShareCodeErrorCode =
  | "MISSING_END_MARKER" | "MISSING_START_MARKER" | "MIXED_MARKERS" | "INVALID_ENCODING"
  | "UNSUPPORTED_VERSION" | "CHECKSUM_MISMATCH" | "DECOMPRESS_FAILED" | "INVALID_PAYLOAD";

export class ShareCodeError extends Error {
  readonly code: ShareCodeErrorCode;
  constructor(code: ShareCodeErrorCode) {
    super(code);
    this.name = "ShareCodeError";
    this.code = code;
  }
}

const MAX_TEXT = 64 * 1024;
const MAX_RAW = 256 * 1024;
// [version u8, compression u8, uncompressed CRC32 u32be, raw or raw-DEFLATE body]
const HEADER = 6;
const markers = { loadout: "N3L1", item: "N3I1" } as const;

function frame(marker: string, body: string): string {
  return marker + "-START:" + body + ":" + marker + "-END";
}

/** Return a single normalized frame. Never pick a winner between two pasted codes. */
export function extractShareCode(text: string): string {
  if (typeof text !== "string" || text.length > MAX_TEXT || new TextEncoder().encode(text).length > MAX_TEXT) {
    throw new ShareCodeError("INVALID_ENCODING");
  }
  const [start, anotherStart] = text.matchAll(/(N3[LI]\d+)-START:/g);
  const [end, anotherEnd] = text.matchAll(/:(N3[LI]\d+)-END/g);
  if (anotherStart || anotherEnd) throw new ShareCodeError("MIXED_MARKERS");
  if (!start) throw new ShareCodeError("MISSING_START_MARKER");
  if (!end) throw new ShareCodeError("MISSING_END_MARKER");
  const from = start.index + start[0].length;
  if (start[1] !== end[1] || end.index < from) throw new ShareCodeError("MIXED_MARKERS");
  if (start[1] !== markers.item && start[1] !== markers.loadout) throw new ShareCodeError("UNSUPPORTED_VERSION");
  const body = text.slice(from, end.index).replace(/\s/g, "");
  if (!/^[\w-]+$/.test(body) || body.length % 4 === 1) throw new ShareCodeError("INVALID_ENCODING");
  return frame(start[1], body);
}

function base64url(bytes: Uint8Array): string {
  let binary = "";
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary).replaceAll("+", "-").replaceAll("/", "_").replace(/=+$/, "");
}

function unbase64url(body: string) {
  // Alphabet and length were checked during extraction. Reject nonzero unused tail bits too.
  const binary = atob(body.replaceAll("-", "+").replaceAll("_", "/"));
  const bytes = Uint8Array.from(binary, c => c.charCodeAt(0));
  if (bytes.length < HEADER || base64url(bytes) !== body) throw new ShareCodeError("INVALID_ENCODING");
  return bytes;
}

function crc32(bytes: Uint8Array): number {
  let crc = 0xffff_ffff;
  for (const byte of bytes) {
    crc ^= byte;
    for (let bit = 0; bit < 8; bit++) crc = (crc >>> 1) ^ ((crc & 1) ? 0xedb8_8320 : 0);
  }
  return ~crc >>> 0;
}

async function inflate(bytes: Uint8Array<ArrayBuffer>) {
  try {
    const reader = new Blob([bytes]).stream().pipeThrough(new DecompressionStream("deflate-raw")).getReader();
    const chunks: Uint8Array[] = [];
    let size = 0;
    for (;;) {
      const { value, done } = await reader.read();
      if (done) break;
      size += value.length;
      if (size > MAX_RAW) {
        await reader.cancel();
        throw new ShareCodeError("DECOMPRESS_FAILED");
      }
      chunks.push(value);
    }
    const raw = new Uint8Array(size);
    let offset = 0;
    for (const chunk of chunks) {
      raw.set(chunk, offset);
      offset += chunk.length;
    }
    return raw;
  } catch {
    throw new ShareCodeError("DECOMPRESS_FAILED");
  }
}

async function encodeFrame(kind: DecodedShareCode["kind"], bytes: number[]): Promise<string> {
  valid(bytes.length <= MAX_RAW);
  const raw = Uint8Array.from(bytes);
  const stream = new Blob([raw]).stream().pipeThrough(new CompressionStream("deflate-raw"));
  const compressed = new Uint8Array(await new Response(stream).arrayBuffer());
  const body = compressed.length < raw.length ? compressed : raw;
  const result = new Uint8Array(HEADER + body.length);
  result[0] = 1;
  result[1] = body === raw ? 0 : 1;
  new DataView(result.buffer).setUint32(2, crc32(raw), false);
  result.set(body, HEADER);
  const code = frame(markers[kind], base64url(result));
  if (code.length > MAX_TEXT) throw new ShareCodeError("INVALID_ENCODING");
  return code;
}

function valid(condition: unknown): asserts condition {
  if (!condition) throw new ShareCodeError("INVALID_PAYLOAD");
}

// The declaration order of each tuple below is part of V1. Constants need no bytes.
// Pack small fields LSB first, reserving the next flag byte only when needed. Keeping
// whole-byte numbers aligned lets DEFLATE reuse them across different slot masks.
class Writer {
  readonly bytes: number[] = [];
  private flagsAt = 0;
  private used = 8;

  align() { this.used = 8; }

  write(value: number, width: number) {
    if (width === 8) {
      this.bytes.push(value);
      return;
    }
    if (this.used < 8) {
      this.bytes[this.flagsAt] |= (value << this.used) & 255;
      value >>>= 8 - this.used;
    }
    this.used += width;
    if (this.used > 8) {
      this.flagsAt = this.bytes.push(value) - 1;
      this.used -= 8;
    }
  }
}

class Reader {
  private readonly bytes: Uint8Array;
  private offset = 0;
  private flags = 0;
  private left = 0;

  constructor(bytes: Uint8Array) { this.bytes = bytes; }

  align() {
    valid(this.flags === 0);
    this.left = 0;
  }

  read(width: number): number {
    if (width === 8) {
      valid(this.offset < this.bytes.length);
      return this.bytes[this.offset++];
    }
    if (this.left < width) {
      this.flags |= this.read(8) << this.left;
      this.left += 8;
    }
    const value = this.flags & ((1 << width) - 1);
    this.flags >>>= width;
    this.left -= width;
    return value;
  }

  done() { return this.offset === this.bytes.length && this.flags === 0; }
}

type Codec<T> = {
  read(input: Reader): T;
  write(out: Writer, value: T): void;
};

// Use canonical unsigned LEB128 above eight bits. Always bound counts before allocation.
function uint(max: number): Codec<number> {
  const width = Math.min(8, 32 - Math.clz32(max));
  return {
    read(input) {
      if (max <= 255) {
        const value = input.read(width);
        valid(value <= max);
        return value;
      }
      let value = 0;
      for (let scale = 1; scale <= max; scale *= 128) {
        const byte = input.read(8);
        value += (byte & 127) * scale;
        valid(value <= max);
        if (byte < 128) {
          valid(scale === 1 || byte !== 0);
          return value;
        }
      }
      throw new ShareCodeError("INVALID_PAYLOAD");
    },
    write(out, value) {
      valid(Number.isInteger(value) && value >= 0 && value <= max);
      while (max > 255 && value >= 128) {
        out.write(128 | (value & 127), 8);
        value >>>= 7;
      }
      out.write(value, width);
    },
  };
}

function choice<const T extends string | number | boolean | null>(...values: T[]): Codec<T> {
  const index = uint(values.length - 1);
  return {
    read: input => values[values.length === 1 ? 0 : index.read(input)],
    write(out, value) {
      if (values.length === 1) valid(value === values[0]);
      else index.write(out, values.indexOf(value));
    },
  };
}

function struct<T extends object>(fields: { [K in keyof T]: Codec<T[K]> }): Codec<T> {
  const keys = Object.keys(fields) as (keyof T)[];
  return {
    read(input) {
      const value = {} as T;
      for (const key of keys) value[key] = fields[key].read(input);
      return value;
    },
    write(out, value) {
      valid(value && typeof value === "object" && !Array.isArray(value) && Object.keys(value).length === keys.length);
      for (const key of keys) {
        valid(Object.hasOwn(value, key));
        fields[key].write(out, value[key]);
      }
    },
  };
}

function list<T>(max: number, element: Codec<T>): Codec<T[]> {
  const count = uint(max);
  return {
    read: input => Array.from({ length: count.read(input) }, () => element.read(input)),
    write(out, values) {
      valid(Array.isArray(values));
      count.write(out, values.length);
      for (const value of values) element.write(out, value);
    },
  };
}

function tuple<T extends unknown[]>(
  length: T["length"], element: Codec<T[number]> | ((index: number) => Codec<T[number]>),
): Codec<T> {
  const fields = Array.from({ length }, (_, i) => typeof element === "function" ? element(i) : element);
  return {
    read: input => fields.map(field => field.read(input)) as T,
    write(out, values) {
      valid(Array.isArray(values) && values.length === length);
      fields.forEach((field, i) => field.write(out, values[i]));
    },
  };
}

function nullable(max: number): Codec<number | null> {
  const code = uint(max + 1);
  return {
    read(input) {
      const n = code.read(input);
      return n === 0 ? null : n - 1;
    },
    write(out, n) {
      valid(n === null || (Number.isInteger(n) && n >= 0));
      code.write(out, n === null ? 0 : n + 1);
    },
  };
}

// Item IDs and random seeds use fixed-width big-endian words.
function word(bytes: 2 | 4, minimum = 0): Codec<number> {
  return {
    read(input) {
      let n = 0;
      for (let i = 0; i < bytes; i++) n = n * 256 + input.read(8);
      valid(n >= minimum);
      return n;
    },
    write(out, n) {
      valid(Number.isInteger(n) && n >= minimum && n < 256 ** bytes);
      for (let i = bytes - 1; i >= 0; i--) out.write((n >>> (8 * i)) & 255, 8);
    },
  };
}

const u8 = uint(0xff);
const u16 = uint(0xffff);
const u32 = uint(0xffff_ffff);
const bool = choice(false, true);
const build = choice("3.0.2.0", "3.1.1.0");
const ids = Array.from({ length: 30 }, (_, i) => ("r" + String(i + 1).padStart(2, "0")) as LocalId);
const ref = choice(null, ...ids);
const coverage = list(6, choice("partial_inventory", "opaque_configuration", "unavailable_shortcuts",
  "shortcut_counts_unavailable", "unverified_history", "reserved_data"));

const effectData = struct({
  effect_id: uint(0xffff_fffe), value: u32, group: u16, roll: u8, category: uint(63),
  role: choice(0, 1, 2, 3), fixed: bool, star: bool, skill: bool, familiarity: bool,
});
const effect: Codec<RecordV1["effects"][number]> = {
  read: input => bool.read(input) ? effectData.read(input) : null,
  write(out, value) {
    bool.write(out, value !== null);
    if (value !== null) effectData.write(out, value);
  },
};

const recordKind = choice("equipment", "soul_core", "scroll");
const recordBase = struct({
  ref: choice(...ids), item_id: word(2, 1),
  effects: tuple<RecordV1["effects"]>(7, effect),
  audit: struct({
    status: choice("unverified"), evidence_kind: choice("snapshot"),
    reason_codes: tuple<["local_audit_required"]>(1, choice("local_audit_required")),
  }),
  coverage,
});
const gearFields = struct({
  level: u16, rarity: u8, quantity: u16, level_before_forge: u16, plus: u16, familiarity: u32,
  hell: bool, hell_skill: u16, enhanced_skill: u16, set_bonus_plus: bool, seed: word(2), appearance_id: u16,
});
const scrollFields = struct({
  level: u16, rarity: u8, seed: word(4), revision: u8, playthrough: nullable(0xff),
  recommended_level: u16, completion_salt: u16, transfer_count: u32, attempts: u8,
  finished: bool, mirror_rarity: u8,
});

const record: Codec<RecordV1> = {
  read(input) {
    input.align();
    const kind = recordKind.read(input);
    const base = recordBase.read(input);
    return kind === "scroll"
      ? { ...base, kind, fields: scrollFields.read(input) }
      : { ...base, kind, fields: gearFields.read(input) };
  },
  write(out, value) {
    valid(value && typeof value === "object");
    const { kind, fields, ...base } = value;
    out.align();
    recordKind.write(out, kind);
    recordBase.write(out, base);
    if (kind === "scroll") scrollFields.write(out, fields);
    else gearFields.write(out, fields);
  },
};

const codes = [0, 1, 13, 4, 5, 6, 7, 8, 9, 10, 15] as const;
type Style = LoadoutV1["styles"][number];
// The contract fixes these discriminants by index. Check on write and reconstruct on read.
const style = (index: number) => struct({
  style: choice(index === 0 ? "samurai" : "ninja"), guardian_id: u32,
  positions: tuple<Style["positions"]>(11, i => struct({ code: choice(codes[i]), ref })),
  shortcuts: tuple<Style["shortcuts"]>(16, struct({ item_id: nullable(0xffff), count: nullable(0xffff) })),
});
const core = (slot: number) => struct({
  slot: choice(slot), polarity: choice(slot < 2 ? "yang" : "yin"), ref,
}) as Codec<LoadoutV1["cores"][number]>;
const pair = tuple<[number, number]>(2, u16);
const loadout: Codec<LoadoutV1> = struct({
  schema: choice("nioh3-loadout/v1"), game: choice("Nioh3"), build, origin: choice("active", "shrine"),
  coverage, character: struct({ level: u32, attributes: tuple<LoadoutV1["character"]["attributes"]>(7, u32) }),
  styles: tuple<LoadoutV1["styles"]>(2, style),
  cores: tuple<LoadoutV1["cores"]>(8, core),
  records: list(30, record),
  configuration: struct({
    bindings: list(5894, u16), controls: list(27, pair), skills: list(2000, tuple<[number, number, number]>(3, u16)),
    prestige: list(200, pair), allocations: list(10, u32), benefits: list(4, tuple<[number, number]>(2, u32)),
  }),
});
const item = struct<SingleItemV1>({ build, position: uint(29), record });

function kindAt(position: number): RecordV1["kind"] {
  if (position >= 22) return "soul_core";
  return codes[position % 11] === 15 ? "scroll" : "equipment";
}

// Match the ordered tuples and local-reference checks in the desktop package reader.
// Item availability, compatibility with a particular save and legality remain local review decisions.
function checkLayout(pkg: LoadoutV1) {
  const kinds = new Map(pkg.records.map(r => [r.ref, r.kind]));
  valid(kinds.size === pkg.records.length);
  const slots = [...pkg.styles.flatMap(style => style.positions), ...pkg.cores];
  for (const [i, slot] of slots.entries()) {
    valid(slot.ref === null || kinds.get(slot.ref) === kindAt(i));
  }
}

// Include the frame kind under the checksum so changing both markers cannot reinterpret the body.
const bodyKind = choice("loadout", "item");

function itemBytes(input: SingleItemV1) {
  valid(input && typeof input === "object");
  const { build, position, record } = input;
  const out = new Writer();
  bodyKind.write(out, "item");
  item.write(out, { build, position, record });
  valid(record.kind === kindAt(position));
  return out.bytes;
}

export async function encodeSingleItemShareCode(input: SingleItemV1): Promise<string> {
  return encodeFrame("item", itemBytes(input));
}

export async function encodeLoadoutShareCode(pkg: LoadoutPackageV1): Promise<string> {
  const out = new Writer();
  bodyKind.write(out, "loadout");
  loadout.write(out, pkg);
  checkLayout(pkg);
  return encodeFrame("loadout", out.bytes);
}

export async function decodeShareCode(text: string): Promise<DecodedShareCode> {
  const code = extractShareCode(text);
  const bytes = unbase64url(code.split(":")[1]);
  if (bytes[0] !== 1) throw new ShareCodeError("UNSUPPORTED_VERSION");
  if (bytes[1] > 1) throw new ShareCodeError("INVALID_ENCODING");
  const body = bytes.subarray(HEADER);
  const raw = bytes[1] === 1 ? await inflate(body) : body;
  if (crc32(raw) !== new DataView(bytes.buffer).getUint32(2, false)) throw new ShareCodeError("CHECKSUM_MISMATCH");
  const input = new Reader(raw);
  const kind = bodyKind.read(input);
  valid(code.startsWith(markers[kind]));
  if (kind === "item") {
    const decoded = item.read(input);
    valid(input.done() && decoded.record.kind === kindAt(decoded.position));
    return { kind, ...decoded };
  }
  const pkg = loadout.read(input);
  valid(input.done());
  checkLayout(pkg);
  return { kind, package: pkg };
}

/**
 * Build a standalone package for item review. Do not auto-equip it: in an equip
 * request the other null slots would explicitly clear existing gear.
 */
export function singleItemToLoadoutPackage(input: SingleItemV1): LoadoutPackageV1 {
  itemBytes(input);
  const { build, position, record } = input;
  const target = (index: number) => index === position ? "r01" : null;
  const makeStyle = <S extends Style["style"]>(style: S, offset: number) => ({
    style, guardian_id: 0,
    positions: codes.map((code, i) => ({ code, ref: target(offset + i) })) as Style["positions"],
    shortcuts: Array.from({ length: 16 }, () => ({ item_id: null, count: null })) as Style["shortcuts"],
  });
  return {
    schema: "nioh3-loadout/v1", game: "Nioh3", build, origin: "active",
    coverage: ["opaque_configuration", "unavailable_shortcuts"],
    character: { level: 0, attributes: [0, 0, 0, 0, 0, 0, 0] },
    styles: [makeStyle("samurai", 0), makeStyle("ninja", 11)],
    cores: Array.from({ length: 8 }, (_, slot) => ({
      slot, polarity: slot < 2 ? "yang" : "yin", ref: target(22 + slot),
    })) as LoadoutV1["cores"],
    records: [{ ...structuredClone(record), ref: "r01" }],
    configuration: { bindings: [], controls: [], skills: [], prestige: [], allocations: [], benefits: [] },
  };
}
