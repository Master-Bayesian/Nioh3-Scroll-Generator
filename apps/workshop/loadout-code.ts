import {SeriesReader, SeriesWriter} from "../desktop/src/packed-series";

/**
 * Loadout codes (配装码, #16): one or more equipment pieces as a short text a
 * player can paste anywhere. The legacy N3E1 and N3E2 codes use base64url:
 *
 *   count, then per piece: item_id, level, level_before_forge, plus, rarity,
 *   hell (0, or hell_skill + 1), effect count, then per effect
 *   (effect_id + 1 mod 2^32) * 2 + star, so an empty slot (0xFFFFFFFF) is one
 *   byte, and value; and a 16-bit checksum of everything before it.
 *
 * V2 adds the enhanced skill after Hell. V3 groups unsigned fields into
 * columns and stores effect rows together or by slot. The codec never needs the item
 * table; callers check that the items and effects exist.
 */

export interface LoadoutPiece {
  item_id: number;
  level: number;
  level_before_forge: number;
  plus: number;
  rarity: number;
  hell?: boolean;
  hell_skill?: number;
  enhanced_skill?: number;
  effects: { effect_id: number; value: number; star?: boolean }[];
}

/** A decoded piece always says whether it is a hell item. */
export type DecodedPiece = LoadoutPiece & { hell: boolean; hell_skill: number; enhanced_skill?: number };

export const LOADOUT_PREFIX = "N3E1-";
export const LOADOUT_PREFIX_V2 = "N3E2-";
export const LOADOUT_PREFIX_V3 = "N3E3-";
const MAX_PIECES = 64;
export const COLLECTION_LIMIT = 100;
const MAX_EFFECTS = 7;

function checksum(bytes: number[]): number {
  let hash = 0x811c9dc5;
  for (const byte of bytes) hash = Math.imul(hash ^ byte, 0x01000193) >>> 0;
  return (hash ^ (hash >>> 16)) & 0xffff;
}

function pushVarint(out: number[], value: number) {
  if (!Number.isSafeInteger(value) || value < 0) throw new Error("装备数据里有无法写入配装码的数值。");
  do {
    let byte = value % 128;
    value = Math.floor(value / 128);
    if (value > 0) byte |= 0x80;
    out.push(byte);
  } while (value > 0);
}

const INVALID = "配装码无效：可能复制不完整或被改动过。请重新完整复制以 N3E 开头的整段文字。";

class Reader {
  offset = 0;
  constructor(private bytes: Uint8Array) {}
  varint(limit = 0xffffffff): number {
    let value = 0;
    let scale = 1;
    for (;;) {
      if (this.offset >= this.bytes.length || scale > 2 ** 35) throw new Error(INVALID);
      const byte = this.bytes[this.offset++];
      value += (byte & 0x7f) * scale;
      if (!(byte & 0x80)) break;
      scale *= 128;
    }
    if (value > limit) throw new Error(INVALID);
    return value;
  }
}

function toBase64Url(bytes: number[]): string {
  let binary = "";
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary).replaceAll("+", "-").replaceAll("/", "_").replace(/=+$/, "");
}

function fromBase64Url(text: string): Uint8Array {
  if (!/^[A-Za-z0-9_-]*$/.test(text)) throw new Error(INVALID);
  let binary: string;
  try {
    binary = atob(text.replaceAll("-", "+").replaceAll("_", "/") + "===".slice((text.length + 3) % 4));
  } catch {
    throw new Error(INVALID);
  }
  return Uint8Array.from(binary, char => char.charCodeAt(0));
}

const U16 = 0xffff, U32 = 0xffff_ffff;
const maxCodeLength = 16 * 1024;
type Effect = LoadoutPiece["effects"][number];

// The collection has a smaller schema than the full share format. Keep all
// slots, even when a vacant slot has a nonzero value. A skill is interpreted
// by the same Hell flag as in V1 and V2.
function compactBytes(pieces: LoadoutPiece[], bySlot: boolean) {
  const out = new SeriesWriter();
  // 0..62 represent 1..63. Escape 63 covers the rest of the collection.
  out.put(Math.min(63,pieces.length - 1), 6);
  if (pieces.length >= 64) out.put(pieces.length-64, 6);
  out.put(Number(bySlot), 1);
  out.write(pieces.map(p => p.item_id), U16);
  out.write(pieces.map(p => p.level), U16);
  out.write(pieces.map(p => p.level_before_forge ^ p.level), U16);
  out.write(pieces.map(p => p.plus), U16);
  out.write(pieces.map(p => p.rarity), 255);
  out.write(pieces.map(p => Number(!!p.hell)), 1);
  out.write(pieces.map(p => (p.hell ? p.hell_skill : p.enhanced_skill) ?? 0), U16);
  out.write(pieces.map(p => p.effects.length), MAX_EFFECTS);
  const writeEffects = (effects: Effect[]) => {
    out.write(effects.map(e => (e.effect_id + 1) >>> 0), U32);
    out.write(effects.map(e => e.value), U32);
    out.write(effects.map(e => Number(!!e.star)), 1);
  };
  if (bySlot) {
    for (let i = 0; i < MAX_EFFECTS; i++) writeEffects(pieces.filter(p => p.effects.length > i).map(p => p.effects[i]));
  } else writeEffects(pieces.flatMap(p => p.effects));
  return out.bytes;
}

function readCompact(bytes: Uint8Array): DecodedPiece[] {
  const input = new SeriesReader(bytes);
  const first = input.take(6);
  const n = first === 63 ? 64 + input.take(6) : first + 1;
  if (n > COLLECTION_LIMIT) throw new Error(INVALID);
  const bySlot = input.take(1);
  const items = input.read(n,U16);
  const levels = input.read(n,U16);
  const forge = input.read(n,U16);
  const plus = input.read(n,U16);
  const rarity = input.read(n,255);
  const hell = input.read(n,1);
  const skills = input.read(n,U16);
  const counts = input.read(n,MAX_EFFECTS);
  const pieces: DecodedPiece[] = items.map((item_id,i) => ({
    item_id,level:levels[i],level_before_forge:forge[i] ^ levels[i],plus:plus[i],rarity:rarity[i],
    hell:!!hell[i],hell_skill:hell[i] ? skills[i] : 0,
    ...(!hell[i] && skills[i] ? {enhanced_skill:skills[i]} : {}),effects:[],
  }));
  function readEffects(size: number) {
    const ids = input.read(size,U32), values = input.read(size,U32), stars = input.read(size,1);
    return ids.map((id,i) => ({effect_id:(id-1) >>> 0,value:values[i],star:!!stars[i]}));
  }
  if (bySlot) {
    for (let i = 0; i < MAX_EFFECTS; i++) {
      const rows = pieces.filter((_,j) => counts[j] > i);
      const effects = readEffects(rows.length);
      rows.forEach((p,j) => p.effects.push(effects[j]));
    }
  } else {
    const all = readEffects(counts.reduce((a,b) => a+b,0));
    let offset = 0;
    pieces.forEach((p,i) => {
      p.effects = all.slice(offset, offset+counts[i]);
      offset += counts[i];
    });
  }
  input.finish();
  return pieces;
}

function checked(value: number, max: number) {
  if (!Number.isInteger(value) || value < 0 || value > max) throw new Error("装备数据里有无法写入配装码的数值。");
  return value;
}

function codeChecksum(body: number[], compact: boolean) {
  return checksum(compact ? [0x4e, 0x33, 0x45, 3, ...body] : body);
}

function frame(prefix: string, body: number[]) {
  const sum = codeChecksum(body, prefix === LOADOUT_PREFIX_V3);
  return prefix + toBase64Url([...body, sum & 0xff, sum >> 8]);
}

export function encodeLoadout(pieces: LoadoutPiece[], format: "compact" | "legacy" = "compact"): string {
  if (!pieces.length) throw new Error("没有可以生成配装码的装备。");
  const limit = format === "legacy" ? MAX_PIECES : COLLECTION_LIMIT;
  if (pieces.length > limit) throw new Error("一个配装码最多包含 " + limit + " 件装备。");
  const hasEnhanced = pieces.some(piece => !piece.hell && (piece.enhanced_skill ?? 0) > 0);
  const out: number[] = [];
  pushVarint(out, pieces.length);
  for (const piece of pieces) {
    for (const n of [piece.item_id,piece.level,piece.level_before_forge,piece.plus,
      (piece.hell ? piece.hell_skill : piece.enhanced_skill) ?? 0]) checked(n,U16);
    checked(piece.rarity,255);
    checked(piece.effects.length,MAX_EFFECTS);
    pushVarint(out, piece.item_id);
    pushVarint(out, piece.level);
    pushVarint(out, piece.level_before_forge);
    pushVarint(out, piece.plus);
    pushVarint(out, piece.rarity);
    pushVarint(out, piece.hell ? (piece.hell_skill ?? 0) + 1 : 0);
    if (hasEnhanced) pushVarint(out, !piece.hell ? piece.enhanced_skill ?? 0 : 0);
    pushVarint(out, piece.effects.length);
    for (const effect of piece.effects) {
      checked(effect.effect_id,U32);
      checked(effect.value,U32);
      pushVarint(out, ((effect.effect_id + 1) % 2 ** 32) * 2 + (effect.star ? 1 : 0));
      pushVarint(out, effect.value);
    }
  }
  const previous = frame(hasEnhanced ? LOADOUT_PREFIX_V2 : LOADOUT_PREFIX, out);
  if (format === "legacy") return previous;
  const flat = compactBytes(pieces,false);
  const grouped = pieces.length > 1 ? compactBytes(pieces,true) : flat;
  const compact = frame(LOADOUT_PREFIX_V3, grouped.length < flat.length ? grouped : flat);
  return pieces.length > MAX_PIECES || compact.length < previous.length ? compact : previous;
}

/** Decode a code; whitespace and line breaks a chat app may add are ignored. */
export function decodeLoadout(code: string): DecodedPiece[] {
  const text = code.replace(/\s+/g, "");
  if (!text) throw new Error("请先粘贴配装码。");
  if (text.length > maxCodeLength) throw new Error(INVALID);
  const upper = text.toUpperCase();
  const isV3 = upper.startsWith(LOADOUT_PREFIX_V3);
  const isV2 = upper.startsWith(LOADOUT_PREFIX_V2);
  const isV1 = upper.startsWith(LOADOUT_PREFIX);
  if (!isV1 && !isV2 && !isV3) {
    if (/N3[LI]\d+(?:-START)?:/i.test(text)) throw new Error("请到“装备与道具 → 配装”导入这段分享码。");
    if (/^N3E\d+-/i.test(text)) throw new Error("这个配装码来自更新的版本，请先更新工具再导入。");
    throw new Error("这不是配装码。配装码以 N3E 开头，请检查复制的内容。");
  }
  const encoded = text.slice(LOADOUT_PREFIX.length);
  const bytes = fromBase64Url(encoded);
  if (toBase64Url(Array.from(bytes)) !== encoded) throw new Error(INVALID);
  if (bytes.length < 3) throw new Error(INVALID);
  const body = Array.from(bytes.subarray(0, bytes.length - 2));
  const sum = bytes[bytes.length - 2] | (bytes[bytes.length - 1] << 8);
  if (codeChecksum(body, isV3) !== sum) throw new Error(INVALID);
  if (isV3) {
    try { return readCompact(bytes.subarray(0,bytes.length-2)); }
    catch { throw new Error(INVALID); }
  }
  const reader = new Reader(bytes.subarray(0, bytes.length - 2));
  const count = reader.varint(MAX_PIECES);
  if (!count) throw new Error(INVALID);
  const pieces: DecodedPiece[] = [];
  for (let index = 0; index < count; index += 1) {
    const item_id = reader.varint(0xffff);
    const level = reader.varint(0xffff);
    const level_before_forge = reader.varint(0xffff);
    const plus = reader.varint(0xffff);
    const rarity = reader.varint(0xff);
    const hell = reader.varint(0x10000);
    const enhanced_skill = isV2 ? reader.varint(0xffff) : 0;
    const effectCount = reader.varint(MAX_EFFECTS);
    const effects: LoadoutPiece["effects"] = [];
    for (let slot = 0; slot < effectCount; slot += 1) {
      const id = reader.varint(0x1ffffffff);
      const value = reader.varint();
      effects.push({ effect_id: (Math.floor(id / 2) + 2 ** 32 - 1) % 2 ** 32, value, star: id % 2 === 1 });
    }
    pieces.push({
      item_id,
      level,
      level_before_forge,
      plus,
      rarity,
      hell: hell > 0,
      hell_skill: hell > 0 ? hell - 1 : 0,
      ...(enhanced_skill > 0 ? { enhanced_skill } : {}),
      effects,
    });
  }
  if (reader.offset !== bytes.length - 2) throw new Error(INVALID);
  return pieces;
}
