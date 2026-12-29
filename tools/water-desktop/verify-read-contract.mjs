// Run before staging local optimizer packages. Both binaries embed the same schema verbatim.
import {readFile, writeFile} from "node:fs/promises";
import {join,resolve} from "node:path";
import {createHash} from "node:crypto";
const [bin,out] = process.argv.slice(2);
if (!bin || !out) throw Error("Expected a binary directory and the path to a new JSON receipt");
const sha = v => createHash("sha256").update(v).digest("hex");
const source = await readFile(resolve("packages/contracts/loadout-extension.json"),"utf8");
const normalized = source.replaceAll("\r\n","\n");
const lanes = [
  "nioh3-protected-worker.exe",
  "nioh3-studio.exe",
];
const receipts = [];
for (const filename of lanes){
  const binary = await readFile(join(bin,filename));
  const present = binary.includes(Buffer.from(normalized)) || binary.includes(Buffer.from(normalized.replaceAll("\n","\r\n")));
  receipts.push({filename, sha256:sha(binary), present});
}
const report = {schemaSha256:sha(normalized),receipts,pass:receipts.every(x=>x.present)};
await writeFile(out,JSON.stringify(report,null,2)+"\n",{flag:"wx"});
if(!report.pass) throw Error("Desktop and worker must both embed the complete current loadout contract");
console.log("Verified identical embedded loadout contract for both executables.");
