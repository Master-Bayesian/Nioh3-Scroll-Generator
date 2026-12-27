import {test} from "node:test";
import assert from "node:assert/strict";
import {SeriesReader, SeriesWriter} from "../src/packed-series";

test("unsigned columns preserve order, word wrap, sparse tails and mixed bit alignment", () => {
  let state = 14552;
  const next = () => state = (Math.imul(state,1664525)+1013904223) >>> 0;
  const out = new SeriesWriter();
  const columns = [];
  for (const width of Array.from({length:33},(_,i) => i)) {
    const max = 2 ** width - 1;
    for (const n of [0,1,2,3,7,15,32,127]) {
      for (const create of [
        () => max, (i:number) => i%13 ? 0 : next() & 127,
        (i:number) => (max-i) >>> 0, () => next(),
        (i:number) => i%2 ? 0 : max,
      ]) {
        const values = Array.from({length:n},(_,i) => create(i) % (max+1));
        out.write(values,max);
        columns.push({max,values});
      }
    }
  }
  const input = new SeriesReader(Uint8Array.from(out.bytes));
  for (const {max,values} of columns) assert.deepEqual(input.read(values.length,max),values);
  input.finish();
});

test("counts, ranges, unused bits and trailing data are closed", () => {
  const out = new SeriesWriter();
  for (const n of [-1, 256, NaN, 3.5]) assert.throws(() => out.write([n],255));
  assert.throws(() => new SeriesReader(Uint8Array.of()).read(1,1));
  assert.throws(() => new SeriesReader(Uint8Array.of(3)).read(1,2));
  assert.throws(() => new SeriesReader(Uint8Array.of()).read(8193,0));
  assert.throws(() => new SeriesReader(Uint8Array.of(0)).finish());
  const tail = new SeriesReader(Uint8Array.of(0x81));
  assert.equal(tail.take(1),1);
  assert.throws(() => tail.finish());
});
