/**
 * Unsigned columns for the offline sharing formats. Counts and maximum values
 * come from the enclosing schema. Pack the cheapest lossless representation
 * per column, keeping individual values and short flag groups inexpensive.
 */
const bits = (n: number) => 32 - Math.clz32(n);
const widthOf = (values: number[]) => bits(values.reduce((mask, n) => mask | n, 0));
function check(ok: boolean) {
  if (!ok) throw new RangeError("INVALID_PACKED_COLUMN");
}
function tiny(width: number, count: number) {
  return width <= 3 && count * width <= 12;
}

export class SeriesWriter {
  readonly bytes: number[] = [];
  private used = 0;

  put(n: number, width: number) {
    for (let remaining = width; remaining > 0;) {
      if (!this.used) this.bytes.push(0);
      const take = Math.min(8 - this.used, remaining);
      this.bytes[this.bytes.length - 1] |= (n & ((1 << take) - 1)) << this.used;
      n >>>= take;
      this.used = (this.used + take) & 7;
      remaining -= take;
    }
  }

  write(values: number[], max: number) {
    if (!values.length) return;
    for (const n of values) check(Number.isInteger(n) && n >= 0 && n <= max);
    const width = bits(max), count = values.length;
    if (!width) return;
    if (count === 1 && width > 8) {
      const n = values[0];
      const size = !n ? 0 : n < 64 ? 1 : n < 4096 && width > 12 ? 2 : 3;
      this.put(size, 2);
      this.put(n, [0, 6, 12, width][size]);
      return;
    }
    if (count === 1 || tiny(width, count)) {
      for (const n of values) this.put(n, width);
      return;
    }
    const base = values.reduce((a,b) => Math.min(a,b));
    const offsets = values.map(n => n - base);
    const deltas = values.slice(1).map((n, i) => {
      const diff = n - values[i];
      // Signed difference modulo the column's word size.
      const shift = 32 - width;
      const signed = (diff << shift) >> shift;
      return ((signed << 1) ^ (signed >> 31)) >>> 0;
    });
    const present = values.filter(n => n !== 0);
    const lengths = [widthOf(values), widthOf(offsets), widthOf(deltas), widthOf(present)];
    const costs = [count * lengths[0], width + count * lengths[1],
      width + (count - 1) * lengths[2], count + present.length * lengths[3]];
    const mode = costs.indexOf(Math.min(...costs));
    this.put(mode, 2);
    this.put(lengths[mode], bits(width));
    if (mode === 1) this.put(base, width);
    if (mode === 2) this.put(values[0], width);
    if (mode === 3) for (const n of values) this.put(Number(n !== 0), 1);
    for (const n of [values, offsets, deltas, present][mode]) this.put(n, lengths[mode]);
  }
}

export class SeriesReader {
  private offset = 0;
  constructor(private bytes: Uint8Array) {}

  take(width: number) {
    check(this.offset + width <= this.bytes.length * 8);
    let n = 0;
    for (let read = 0; read < width;) {
      const bit = this.offset & 7;
      const take = Math.min(8 - bit, width - read);
      n |= ((this.bytes[this.offset >>> 3] >>> bit) & ((1 << take) - 1)) << read;
      read += take;
      this.offset += take;
    }
    return n >>> 0;
  }

  read(count: number, max: number): number[] {
    check(Number.isInteger(count) && count >= 0 && count <= 8192);
    const width = bits(max);
    if (!count || !width) return Array<number>(count).fill(0);
    const single = count === 1 && width > 8;
    const direct = count === 1 || tiny(width, count);
    const mode = direct ? 0 : this.take(2);
    const size = single ? [0, 6, 12, width][this.take(2)] : direct ? width : this.take(bits(width));
    check(size <= width);
    let base = mode === 1 || mode === 2 ? this.take(width) : 0;
    const mask = mode === 3 ? Array.from({length:count}, () => this.take(1)) : null;
    const values: number[] = [];
    for (let i = 0; i < count; i++) {
      let value = base;
      if (mode === 2) {
        if (i) {
          const delta = this.take(size);
          const signed = (delta >>> 1) ^ -(delta & 1);
          base = value = (base + signed + 2 ** width) % 2 ** width;
        }
      } else if (!mask || mask[i]) value += this.take(size);
      check(value <= max);
      values.push(value);
    }
    return values;
  }

  finish() {
    const rest = this.bytes.length * 8 - this.offset;
    check(rest < 8 && this.take(rest) === 0);
  }
}
