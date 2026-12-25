import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { createHash } from "node:crypto";
import { existsSync, readFileSync } from "node:fs";
import { test } from "node:test";

import { SCROLL_ROUTE_REASONS } from "../../../packages/contracts/scroll-route";
import { SCROLL_ROUTE_REASON_LABELS } from "../../workshop/scroll-route-ui";

test("route producer, additive contract and localized reasons agree", () => {
  const source = readFileSync("crates/nioh3-protected/src/scroll_route.rs", "utf8").split("#[cfg(test)]")[0].split("fn preflight_targets(")[1];
  const reasons = [...new Set([...source.matchAll(/"([a-z]+(?:_[a-z]+)+)"/g)].map(match => match[1])
    .filter(reason => !source.includes('"' + reason + '":') && !source.includes('["' + reason + '"]')
      && !["already_satisfied", "depth_limit", "state_limit", "time_limit", "insufficient_data"].includes(reason)))].sort();
  const schema = JSON.parse(readFileSync("packages/contracts/scroll-route-extension.json", "utf8"));
  assert.deepEqual(reasons, [...SCROLL_ROUTE_REASONS].sort());
  assert.deepEqual(schema.definitions.ScrollRoutePlan.properties.reason_code.enum.filter(Boolean).sort(), reasons);
  assert.deepEqual(Object.keys(SCROLL_ROUTE_REASON_LABELS).sort(), reasons);
});

const engineeringDocs = "docs/engineering/";
const gateDocName = "EXPLICIT_CONTRACTS_GATE.md";
const gateDoc = engineeringDocs + gateDocName;
const engineeringDiscipline = engineeringDocs + "ENGINEERING_DISCIPLINE.md";
const pc3Host = "crates/nioh3-protected/src/pc30001.rs";
const pc3Workshop = "apps/workshop/pc3-equipment-edit.ts";
const protectedContract = "crates/nioh3-protected/src/contract.rs";
const brokerSchemas = "apps/tauri/src-tauri/src/worker_schemas.rs";
const validators = ["patch", "check_hell", "check_enhanced_skill"] as const;
const expectedBounds = {
  PC3_LEVEL_CAP: 200,
  PC3_PLUS_CAP: 120,
  PC3_RARITY_CAP: 5,
  PC3_MODDED_FAMILIARITY_CAP: 2_147_483_647,
} as const;

const repoFile = (path: string) => new URL("../../../" + path, import.meta.url);
const readSource = (path: string) => readFileSync(repoFile(path), "utf8");

function assertGateRouter(docExists: boolean, router: string): void {
  assert.ok(docExists, "Missing " + gateDoc);
  assert.ok(router.includes("](" + gateDocName + ")"), engineeringDiscipline + " must link to " + gateDoc);
}

// Preserve offsets while hiding nested comments and Rust literals from brace scanning.
// A character literal consumes a closing quote, unlike a lifetime such as 'static.
function rustCode(source: string, keepLiterals = false): string {
  const opaque = /\/\/[^\r\n]*|\/\*|\b[bc]?r(#*)"|"(?:\\[\s\S]|[^"\\])*"|'(?:[^'\\\r\n]|\\(?:x[\da-fA-F]{2}|u\{[\da-fA-F_]+\}|[\s\S]))'/g;
  const parts: string[] = [];
  let offset = 0;
  for (let token = opaque.exec(source); token; token = opaque.exec(source)) {
    const comment = token[0].startsWith("/");
    if (token[0] === "/*") {
      const marks = /\/\*|\*\//g;
      marks.lastIndex = opaque.lastIndex;
      for (let depth = 1; depth > 0;) {
        const mark = marks.exec(source);
        assert.ok(mark, "Unclosed Rust block comment");
        depth += mark[0] === "/*" ? 1 : -1;
      }
      opaque.lastIndex = marks.lastIndex;
    } else if (token[1] !== undefined) {
      const close = '"' + token[1];
      const end = source.indexOf(close, opaque.lastIndex);
      assert.ok(end >= 0, "Unclosed Rust raw string literal");
      opaque.lastIndex = end + close.length;
    }
    parts.push(source.slice(offset, token.index));
    const span = source.slice(token.index, opaque.lastIndex);
    parts.push(keepLiterals && !comment ? span : span.replace(/[^\r\n]/g, " "));
    offset = opaque.lastIndex;
  }
  parts.push(source.slice(offset));
  return parts.join("");
}

function macroTreeEnd(code: string, start: number): number {
  const closing: Record<string, string> = {"{": "}", "(": ")", "[": "]"};
  const delimiters = [closing[code[start]]];
  for (let index = start + 1; index < code.length; index++) {
    const char = code[index];
    if (Object.hasOwn(closing, char)) delimiters.push(closing[char]);
    else if (char === "}" || char === ")" || char === "]") {
      assert.equal(delimiters.pop(), char, "Unbalanced signature macro");
      if (!delimiters.length) return index;
    }
  }
  assert.fail("Unclosed signature macro");
}

function rustFunctionBody(source: string, name: string): string {
  const code = rustCode(source);
  const signature = new RegExp("\\bfn\\s+" + name + "\\b\\s*(?=[<(])", "g");
  const matches = [...code.matchAll(signature)];
  assert.equal(matches.length, 1, "Expected exactly one Rust function named " + name);
  const delimiters: string[] = [];
  let start = matches[0].index + matches[0][0].length;
  for (; start < code.length; start++) {
    const char = code[start];
    if (char === "!" && /[\p{ID_Continue}]\s*$/u.test(code.slice(0, start))) {
      const tree = /^\s*[({\[]/.exec(code.slice(start + 1));
      if (tree) {
        start = macroTreeEnd(code, start + tree[0].length);
        continue;
      }
    }
    if (!delimiters.length && (char === "{" || char === ";")) break;
    if (char === "-" && code[start + 1] === ">") {
      start++;
      continue;
    }
    // Inside const expressions, angle characters can be comparison or shift operators.
    const inExpression = delimiters.includes("}") || delimiters.includes("]");
    if (char === "(") delimiters.push(")");
    else if (char === "[") delimiters.push("]");
    else if (char === "{") delimiters.push("}");
    else if (char === "<" && !inExpression) delimiters.push(">");
    else if (char === ")" || char === "]" || char === "}" || (char === ">" && !inExpression)) {
      assert.equal(delimiters.pop(), char, "Unbalanced Rust signature for " + name);
    }
  }
  assert.equal(code[start] === "{", true, "Missing Rust body for " + name);
  let depth = 1;
  for (let end = start + 1; end < code.length; end++) {
    if (code[end] === "{") depth++;
    if (code[end] === "}" && --depth === 0) return source.slice(start + 1, end);
  }
  assert.fail("Unclosed Rust body for " + name);
}

function assertDomainErrors(source: string, names: readonly string[]): void {
  for (const name of names) {
    const body = rustCode(rustFunctionBody(source, name));
    // Reject function references passed to combinators as well as direct calls.
    assert.doesNotMatch(body, /\bHostError\s*::\s*(?:r#)?invalid_request\b/,
      "fn " + name + " must use domain-typed errors");
  }
}

function capture(source: string, pattern: RegExp, label: string): string {
  const matches = [...source.matchAll(pattern)];
  assert.equal(matches.length, 1, "Expected exactly one source value for " + label);
  return matches[0][1];
}

function numericLiteral(literal: string): number {
  return Number(literal.replaceAll("_", ""));
}

function assertBoundsParity(host: string, workshop: string): void {
  // The host spells out the generation limits in validate and the owned-edit
  // familiarity ceiling in patch. The workshop uses named constants for all four.
  const generation = rustCode(rustFunctionBody(host, "validate"), true);
  const patch = rustCode(rustFunctionBody(host, "patch"));
  const familiarity = capture(patch,
    /patch\s*\.\s*familiarity\s*\.\s*is_some_and\s*\(\s*\|value\|\s*value\s*>\s*(i32\s*::\s*MAX\s+as\s+u32|[0-9_]+(?:_?u32)?)\s*\)/g,
    "patch familiarity ceiling");
  const hostBounds = {
    PC3_LEVEL_CAP: numericLiteral(capture(generation, /1\s*\.\.=\s*([0-9_]+)\s*\)\s*\.contains\s*\(&v\)/g, "validate level cap")),
    PC3_PLUS_CAP: numericLiteral(capture(generation, /\bn\s*>\s*([0-9_]+)\s*\|\|\s*n\s*>\s*0\s*&&\s*rarity\b/g, "validate plus cap")),
    PC3_RARITY_CAP: numericLiteral(capture(generation, /p\["rarity"\]\s*\.as_u64\(\)\s*\.filter\(\|g\|\s*\*g\s*<=\s*([0-9_]+)\s*\)/g, "validate rarity cap")),
    PC3_MODDED_FAMILIARITY_CAP: familiarity.startsWith("i32") ? 2 ** 31 - 1 : numericLiteral(familiarity.replace(/u32$/, "")),
  };
  const workshopBounds = Object.fromEntries(Object.keys(expectedBounds).map((name) => {
    const declaration = new RegExp("^[\\t ]*(?:export\\s+)?const\\s+" + name + "\\s*=\\s*([0-9_]+)\\s*;", "gm");
    return [name, numericLiteral(capture(workshop, declaration, name))];
  }));
  assert.deepEqual(workshopBounds, hostBounds, "PC3 numeric bounds drifted between workshop and host");
  assert.deepEqual(hostBounds, expectedBounds, "PC3 numeric bounds changed from the E0 baseline");
}

function assertSchemaDigestParity(
  request: Buffer, response: Buffer, workerSource: string, brokerSource: string,
): void {
  const digest = createHash("sha256").update(request).update(response).digest("hex");
  const workerTest = rustCode(rustFunctionBody(workerSource, "pc3_contract_extensions_preserve_base_digest"), true);
  const brokerTest = rustCode(rustFunctionBody(brokerSource, "pc3_protected_schemas_preserve_base_digest"), true);
  const workerPin = capture(workerTest,
    /assert_eq!\s*\(\s*c\s*\.\s*digest\(\)\s*,\s*"([0-9a-f]{64})"\s*,?\s*\)/g, protectedContract);
  const brokerPin = capture(brokerTest,
    /assert_eq!\s*\(\s*installed\s*\.\s*digest\s*,\s*"([0-9a-f]{64})"\s*,?\s*\)/g, brokerSchemas);
  assert.equal(digest, workerPin, "Raw protected schema digest differs from " + protectedContract);
  assert.equal(digest, brokerPin, "Raw protected schema digest differs from " + brokerSchemas);
}

const readSchemas = () => ([
  readFileSync(repoFile("packages/contracts/protected-request.schema.json")),
  readFileSync(repoFile("packages/contracts/protected-response.schema.json")),
] as const);

test("the explicit contracts gate is present and linked from engineering discipline", () => {
  assertGateRouter(existsSync(repoFile(gateDoc)), readSource(engineeringDiscipline));
});

// Overlap Git startup with the independent source and locale checks.
const trackedAgents = promisify(execFile)("git", ["ls-files", "--", "AGENTS.md"], {
  cwd: repoFile(""),
  encoding: "utf8",
});

test("PC3 owned-edit validators use domain errors", () => {
  assertDomainErrors(readSource(pc3Host), validators);
});

test("the validator detector ignores Rust literals and comments and rejects a generic error", () => {
  const body = [
    "fn patch(&'static self) {",
    "  let _ = '}';",
    '  let _ = "} HostError::invalid_request()";',
    '  let _ = br##"} \\" HostError::invalid_request()"##;',
    "  /* } /* nested comment */ HostError::invalid_request() */",
    "  // } HostError::invalid_request()",
    "  if ready { return Ok(()); }",
  ].join("\n");
  assert.doesNotThrow(() => assertDomainErrors(body + "\n}", ["patch"]));
  assert.throws(() => assertDomainErrors(
    body + "\n  return Err(HostError::invalid_request());\n}", ["patch"],
  ), /fn patch must use domain-typed errors/);
});

test("the validator detector skips nested signature expressions and return arrows", () => {
  assert.throws(() => assertDomainErrors(`
    fn patch(_: [u8; { 4 }]) -> Result<(), HostError> {
        Err(HostError::invalid_request())
    }
  `, ["patch"]), /fn patch must use domain-typed errors/);
  assert.doesNotThrow(() => assertDomainErrors(
    "fn patch<F: Fn() -> Result<[u8; { 1 << 2 }], HostError>>(_: F) { }", ["patch"],
  ));
  for (const declaration of [";", ""]) {
    assert.throws(() => assertDomainErrors(
      "fn patch(_: [u8; { 4 }]) -> Result<(), HostError>" + declaration, ["patch"],
    ), /Missing Rust body for patch/);
  }
});

test("the validator detector skips signature macro token trees", () => {
  assert.throws(() => assertDomainErrors(
    "fn patch() -> result_ty!{} { Err(HostError::invalid_request()) }", ["patch"],
  ), /fn patch must use domain-typed errors/);
  assert.throws(() => assertDomainErrors(
    "fn patch() -> ! { panic!(HostError::invalid_request()) }", ["patch"],
  ), /fn patch must use domain-typed errors/);
  for (const tree of ["{ [Err(HostError::invalid_request())] }", "(a < b)", "[x >> 1]"]) {
    assert.doesNotThrow(() => assertDomainErrors(
      "fn patch<T>() -> result_ty! " + tree + " where alias!{ T }: Copy { Ok(()) }", ["patch"],
    ));
  }
});

test("PC3 workshop and host numeric bounds agree", () => {
  assertBoundsParity(readSource(pc3Host), readSource(pc3Workshop));
});

test("the bound detector rejects a workshop plus cap of 121", () => {
  const drifted = readSource(pc3Workshop).replace(/(const PC3_PLUS_CAP\s*=\s*)120\b/, (_, declaration: string) => declaration + "121");
  assert.throws(() => assertBoundsParity(readSource(pc3Host), drifted), /PC3 numeric bounds drifted/);
});

test("raw protected schemas match the worker and Tauri digest pins", () => {
  assertSchemaDigestParity(...readSchemas(), readSource(protectedContract), readSource(brokerSchemas));
});

test("the digest detector rejects a modified schema byte", () => {
  const [request, response] = readSchemas();
  const changed = Buffer.from(request);
  changed[0] ^= 1;
  assert.throws(() => assertSchemaDigestParity(
    changed, response, readSource(protectedContract), readSource(brokerSchemas),
  ), /Raw protected schema digest differs/);
});

const jadeDomain = "crates/nioh3-domain/src/shura_jade.rs";
const jadeHost = "crates/nioh3-protected/src/shura_jade.rs";
const jadeCodes = [
  "JADE_BUDGET_UNDERFLOW", "JADE_GAIN_DELTA_INVALID", "JADE_HELD_CAPACITY",
  "JADE_LEDGER_UNAVAILABLE", "JADE_NOTIFICATION_UNAVAILABLE", "JADE_OVERFLOW",
  "JADE_STACK_ABSENT", "JADE_STAT_UNAVAILABLE",
];

function assertJadeMessages(
  domain: string, hostErrors: string, workshop: string, tsv: string, locales: string,
): void {
  const codes = rustCode(rustFunctionBody(domain, "code"), true);
  assert.deepEqual([...codes.matchAll(/"(JADE_[A-Z_]+)"/g)].map(match => match[1]).sort(),
    jadeCodes, "Rust Jade error codes differ");
  for (const adapter of ["from_save", "from_runtime"]) {
    const body = rustCode(rustFunctionBody(hostErrors, adapter));
    assert.match(body, /::ShuraJadeGain\s*\(\s*gain\s*\)\s*=\s*error\s*\{\s*return\s+Self::coded\(\s*gain\.code\(\),\s*gain\.to_string\(\)\s*\)/,
      "The protected adapter must forward the domain Jade code");
  }
  const messageTable = capture(workshop, /\bconst\s+jadeGainMessages\s*=\s*\{([^}]+)\}\s*as const/g, "Jade messages");
  const messages = [...messageTable.matchAll(/^\s*(JADE_[A-Z_]+)\s*:\s*"([^"]+)",/gm)];
  assert.deepEqual(messages.map(match => match[1]).sort(), jadeCodes, "Workshop Jade error codes differ");

  const rows = tsv.split(/\r?\n/).map(line => line.split("\t"));
  const generated = (JSON.parse(locales) as {ui: Record<string, string[]>}).ui;
  for (const [,code, message] of messages) {
    const matches = rows.filter(row => row[0] === message);
    assert.equal(matches.length, 1, code + " must have one zh-CN message in the locale source");
    const [, english, japanese] = matches[0];
    assert.equal(matches[0].length, 3, code + " must have three locale columns");
    assert.ok(english.trim() && japanese.trim() && english !== message && japanese !== message,
      code + " must have en-US and ja-JP translations");
    assert.deepEqual(generated[message], [english, japanese], code + " has stale generated locales");
  }
}

test("Shura Blood Jade business validators use domain errors", () => {
  assertDomainErrors(readSource(jadeDomain), ["gain"]);
  // The absolute_params and recover functions decode legacy request and receipt shapes.
  assertDomainErrors(readSource(jadeHost), ["requested_edit", "execute"]);
});

test("all eight Jade errors reach the Workshop and three matching locale entries", () => {
  const domain = readSource(jadeDomain);
  const hostErrors = readSource("crates/nioh3-protected/src/error.rs");
  const workshop = readSource("apps/workshop/shura-jade-model.ts");
  const tsv = readSource("apps/workshop/ui-translations.tsv");
  const locales = readSource("apps/workshop/ui-locales.json");
  assertJadeMessages(domain, hostErrors, workshop, tsv, locales);
  const missing = workshop.replace(/^[ \t]*JADE_LEDGER_UNAVAILABLE:.*\r?\n/m, "");
  assert.throws(() => assertJadeMessages(domain, hostErrors, missing, tsv, locales),
    /Workshop Jade error codes differ/);
});

test("equipment batch validation, routing and localized domain errors stay aligned", () => {
  const domain = readSource("crates/nioh3-save/src/character/equipment_batch.rs");
  assertDomainErrors(domain, ["review", "freeze", "apply"]);
  for (const host of ["save_app", "runtime_app"]) {
    assertDomainErrors(readSource("crates/nioh3-protected/src/" + host + ".rs"), ["equipment_batch"]);
  }
  for (const host of [protectedContract, brokerSchemas]) assert.match(readSource(host), /equipment-batch-extension\.json/);
  const workshop = readSource("apps/workshop/public-errors.ts");
  const locales = JSON.parse(readSource("apps/workshop/ui-locales.json")).ui;
  const translations = new Set(readSource("apps/workshop/ui-translations.tsv").split(/\r?\n/));
  for (const suffix of ["EMPTY_TARGETS","DUPLICATE_TARGET","STALE_TARGET","STOREHOUSE_UNAVAILABLE","CAPABILITY_UNSUPPORTED","REVIEW_MISMATCH","NO_ELIGIBLE_TARGETS"]) {
    const code = "EQUIPMENT_BATCH_" + suffix;
    assert.ok(domain.includes('"' + code + '"'));
    const label = workshop.split('/' + code + '/, "')[1]?.split('"')[0];
    assert.ok(label && locales[label]?.length === 2 && translations.has([label, ...locales[label]].join("\t")),code);
  }
});

test("grace seeker additive extension, allowlists, candidate injection and locales stay aligned", () => {
  const extension = JSON.parse(readSource("packages/contracts/grace-seeker-extension.json")) as {
    requests: { properties: { method: { const: string } } }[];
    definitions: Record<string, unknown>;
    job_kinds: string[];
  };
  assert.deepEqual(extension.job_kinds, ["save.grace_search"]);
  assert.equal(extension.requests.length, 1);
  assert.equal(extension.requests[0].properties.method.const, "save.grace_search");
  assert.ok("GraceSearch" in extension.definitions);
  assert.ok(!("CharacterEquipment" in extension.definitions));

  for (const host of [protectedContract, brokerSchemas]) {
    const src = readSource(host);
    assert.match(src, /grace-seeker-extension\.json/);
    assert.match(src, /\binject_grace_candidate\s*\(\s*response\s*\)\s*\?/);
  }
  const broker = readSource("apps/tauri/src-tauri/src/broker.rs");
  const brokerMatches = broker.match(/"save\.grace_search"/g) ?? [];
  assert.equal(brokerMatches.length, 2, "save.grace_search must appear in both broker allowlists");
  assert.match(readSource("apps/desktop/src/public-operation-jobs.ts"), /'save\.grace_search'/);

  const worker = readSource("crates/nioh3-protected/src/save_app/grace_search.rs");
  const errors = readSource("apps/workshop/public-errors.ts");
  const ui = readSource("apps/workshop/GraceSeeker.tsx");
  const locales = (JSON.parse(readSource("apps/workshop/ui-locales.json")) as { ui: Record<string, string[]> }).ui;
  const translations = new Set(readSource("apps/workshop/ui-translations.tsv").split(/\r?\n/));
  for (const code of [
    "GRACE_STALE",
    "GRACE_DIFFICULTY",
    "GRACE_VERSION",
    "GRACE_ITEM",
    "GRACE_MENU",
    "GRACE_TARGET",
    "GRACE_MASK",
  ]) {
    assert.ok(worker.includes(`"${code}"`), `worker missing ${code}`);
    assert.ok(ui.includes(`${code}:`), `GraceSeeker missing ${code}`);
    const label = errors.split(`/\\b${code}\\b/, "`)[1]?.split(`"`)[0];
    assert.ok(
      label && locales[label]?.length === 2 && translations.has([label, ...locales[label]].join("\t")),
      `locale parity missing for ${code}`,
    );
  }

  for (const cssPath of ["apps/workshop/arc.css", "apps/workshop/grace-seeker.css"]) {
    const css = readSource(cssPath);
    assert.doesNotMatch(css, /#[0-9a-fA-F]{3,8}\b/, `${cssPath} must not contain hex color literals`);
  }
  const graceCss = readSource("apps/workshop/grace-seeker.css");
  assert.doesNotMatch(graceCss, /data-theme\s*=\s*["']?dark|prefers-color-scheme\s*:\s*dark/i,
    "grace-seeker.css must stay Light-only");
});

test("title progress legacy and opt-in contracts, 4-namespace receipts, 477 3-locale entries and Light-only CSS stay aligned", () => {
  const reqRaw = readFileSync(repoFile("packages/contracts/protected-request.schema.json"));
  const resRaw = readFileSync(repoFile("packages/contracts/protected-response.schema.json"));
  const combinedSha = createHash("sha256").update(reqRaw).update(resRaw).digest("hex");
  assert.equal(combinedSha, "e72032aba64cbeb56f679a3d4d03372965f99c6dda565bc3fae45b5a1dbacef7");

  const ext = JSON.parse(readSource("packages/contracts/player-editor-extension.json")) as {
    requests: { properties: { method: { const: string }; params: { properties: Record<string, unknown> } } }[];
    definitions: Record<string, { properties: { title_progress?: { properties: { titles: { minItems: number; maxItems: number; items: { properties: { editable: { const: boolean } } } }; ranks: { minItems: number; maxItems: number } } } } }>;
    job_kinds: string[];
  };
  const tpReq = ext.requests.filter((r) => r.properties.method.const === "runtime.title_progress_snapshot");
  assert.equal(tpReq.length, 1);
  const [legacy, enhanced] = (tpReq[0].properties.params as unknown as { oneOf: { properties: Record<string, unknown> }[] }).oneOf;
  assert.deepEqual(Object.keys(legacy.properties), []);
  assert.deepEqual(enhanced.properties.edit_version, { const: 1 });
  assert.ok("TitleProgressReview" in ext.definitions && "TitleProgressEdit" in ext.definitions);
  assert.ok("TitleProgressSnapshot" in ext.definitions);
  const tpDef = ext.definitions.TitleProgressSnapshot.properties.title_progress!.properties;
  assert.equal(tpDef.ranks.minItems, 26);
  assert.equal(tpDef.ranks.maxItems, 26);
  assert.equal(tpDef.titles.minItems, 477);
  assert.equal(tpDef.titles.maxItems, 477);
  assert.equal(tpDef.titles.items.properties.editable.const, false);

  const jobs = ["runtime.title_progress_edit", "runtime.title_progress_recover"];
  const methods = [...jobs, "runtime.title_progress_status", "runtime.title_progress_snapshot"].sort();
  assert.deepEqual(ext.job_kinds.filter((k) => k.includes("title_progress")), jobs);
  assert.deepEqual(ext.requests.map((r) => r.properties.method.const).filter((m) => m.includes("title_progress")).sort(), methods);
  const broker = readSource("apps/tauri/src-tauri/src/broker.rs");
  for (const method of methods) {
    assert.ok(broker.includes('"' + method + '"'));
    assert.equal(rustFunctionBody(broker, "require_public").includes('"' + method + '"'), jobs.includes(method));
  }

  const publicJobs = readSource("apps/desktop/src/public-operation-jobs.ts");
  assert.deepEqual(publicJobs.match(/runtime\.title_progress_\w+/g),jobs);

  // 4-namespace pending receipt union.
  const receipts = readSource("crates/nioh3-protected/src/player_receipts.rs");
  const unionBody = rustCode(rustFunctionBody(receipts, "assert_no_pending"), true);
  for (const ns of ['"prestige-points"', '"player-resources"', "shura_jade::NAMESPACE", '"title-progress"']) {
    assert.ok(unionBody.includes(ns), `assert_no_pending missing ${ns}`);
  }

  // Legacy reads retain their own copy alongside the additive mutation errors.
  const errors = readSource("apps/workshop/public-errors.ts");
  const uiLocales = (JSON.parse(readSource("apps/workshop/ui-locales.json")) as { ui: Record<string, string[]> }).ui;
  const translations = new Set(readSource("apps/workshop/ui-translations.tsv").split(/\r?\n/));
  for (const code of [
    "TITLE_PROGRESS_UNSUPPORTED",
    "TITLE_PROGRESS_REFUSED",
    "TITLE_PROGRESS_STALE",
    "TITLE_PROGRESS_UNAVAILABLE",
    "TITLE_PROGRESS_SNAPSHOT_EXPECTED",
  ]) {
    const label = errors.split(`/\\b${code}\\b/, "`)[1]?.split(`"`)[0];
    assert.ok(
      label && uiLocales[label]?.length === 2 && translations.has([label, ...uiLocales[label]].join("\t")),
      `locale parity missing for ${code}`,
    );
  }

  const messages = [...errors.matchAll(/^  (TITLE_PROGRESS_\w+): "([^"]+)"/gm)];
  const reasons = [...readSource("apps/workshop/title-progress-model.ts").matchAll(/^  ([a-z_]+): "([^"]+)",$/gm)];
  assert.equal(messages.length,18);
  assert.equal(reasons.length,11);
  for (const [,code,label] of [...messages,...reasons]) {
    assert.ok(uiLocales[label]?.length === 2 && translations.has([label,...uiLocales[label]].join("\t")),code);
  }

  // Complete 477-title 3-locale table with unique names and zero Han in en-US.
  const titleLocales = JSON.parse(readSource("apps/workshop/title-progress-locales.json")) as {
    titles: Record<string, Record<"zh-CN" | "en-US" | "ja-JP", { name: string; condition: string }>>;
  };
  const entries = Object.values(titleLocales.titles);
  assert.equal(entries.length, 477);
  for (const loc of ["zh-CN", "en-US", "ja-JP"] as const) {
    const names = new Set<string>();
    for (const entry of entries) {
      const { name, condition } = entry[loc];
      assert.ok(name.trim() && condition.trim(), `Empty ${loc} title text`);
      if (loc === "en-US") {
        assert.doesNotMatch(name + condition, /[\u4e00-\u9fff]/, "Han bleed into en-US title text");
      }
      names.add(name);
    }
    assert.equal(names.size, 477, `${loc} title names must be unique`);
  }

  // Zero #hex in arc.css & prestige-editor.css; Light-only prestige-editor.css.
  for (const cssPath of ["apps/workshop/arc.css", "apps/workshop/prestige-editor.css"]) {
    assert.doesNotMatch(readSource(cssPath), /#[0-9a-fA-F]{3,8}\b/, `${cssPath} must not contain hex color literals`);
  }
  assert.doesNotMatch(readSource("apps/workshop/prestige-editor.css"), /data-theme\s*=\s*["']?dark|prefers-color-scheme\s*:\s*dark/i);

  // Inventory registers prestige exactly once.
  const inv = readSource("tools/ci/inventory.mjs");
  assert.equal((inv.match(/'apps\/workshop\/verify-prestige\.mjs'/g) ?? []).length, 1);
});

test("loadout methods, worker errors, locale coverage and selection bounds stay aligned", () => {
  const extension = JSON.parse(readSource("packages/contracts/loadout-extension.json"));
  const jobs = readSource("apps/desktop/src/public-operation-jobs.ts");
  assert.deepEqual(extension.job_kinds, Object.keys(extension.job_results));
  assert.equal(extension.job_kinds.length, 8);
  assert.ok(extension.job_kinds.includes("save.prepare_loadout_preset"));
  assert.ok(extension.job_kinds.includes("save.prepare_loadout_equip"));
  for (const method of extension.job_kinds) assert.ok(jobs.includes("'" + method + "'"), method);
  const caps = extension.definitions.LoadoutIndex.properties.loadout_index.properties.capabilities;
  assert.equal(caps.maxItems, 6);
  assert.ok(caps.items.enum.includes("prepare_preset"));
  assert.ok(caps.items.enum.includes("prepare_equip"));
  const presetReq = extension.requests.find((r:{properties:{method:{const:string}}}) =>
    r.properties.method.const === "save.prepare_loadout_preset");
  assert.deepEqual(presetReq.properties.params.properties.lock_referenced_items, { const: true });
  assert.equal(presetReq.properties.params.properties.preset_name.maxLength, 32);
  const equipReq = extension.requests.find((r:{properties:{method:{const:string}}}) =>
    r.properties.method.const === "save.prepare_loadout_equip");
  assert.ok(equipReq, "missing save.prepare_loadout_equip request schema");
  const worker = ["loadout.rs", "save_app/loadout.rs"].map(path => readSource("crates/nioh3-protected/src/" + path)).join("\n");
  assert.doesNotMatch(rustCode(worker), /\bHostError\s*::\s*(?:r#)?invalid_request\b/, "loadout business rules must never call HostError::invalid_request");
  const codes = new Set(worker.match(/LOADOUT_[A-Z_]+/g));
  const messages = readSource("apps/workshop/public-errors.ts");
  const locale = JSON.parse(readSource("apps/workshop/ui-locales.json")).ui;
  const labels = new Map([...messages.matchAll(/(LOADOUT_[A-Z_]+): "([^"]+)"/g)].map(m => [m[1], m[2]]));
  assert.deepEqual(new Set(labels.keys()), codes);
  for (const label of labels.values()) assert.equal(locale[label]?.filter(Boolean).length, 2, label);
  const request = extension.requests.find((r:{properties:{method:{const:string}}}) =>
    r.properties.method.const === "save.prepare_loadout_items");
  const max = request.properties.params.properties.selected_refs.maxItems;
  assert.ok(readSource("apps/workshop/loadout-model.ts").includes("selectionLimit = " + max + ";"));
  assert.ok(readSource("apps/workshop/loadout-model.ts").includes("presetNameLimit = " + presetReq.properties.params.properties.preset_name.maxLength + ";"));
  const blockerEnum = extension.definitions.LoadoutReview.properties.loadout_review.properties.write_readiness.properties.preset_blockers.items.enum as string[];
  const equipBlockerEnum = extension.definitions.LoadoutReview.properties.loadout_review.properties.write_readiness.properties.equip_blockers.items.enum as string[];
  const modelSrc = readSource("apps/workshop/loadout-model.ts");
  for (const blocker of blockerEnum) assert.ok(modelSrc.includes(blocker + ":"), "missing preset blocker copy: " + blocker);
  for (const blocker of equipBlockerEnum) assert.ok(modelSrc.includes(blocker + ":"), "missing equip blocker copy: " + blocker);
  assert.doesNotMatch(readSource("apps/workshop/loadout.css"), /#[0-9a-fA-F]{3,8}\b/);
});

test("the local AGENTS.md is untracked", async () => {
  assert.equal((await trackedAgents).stdout, "", "Root AGENTS.md must stay local and gitignored");
});

test("FB-20261225-001: player resource module reasons, error codes, extension schema, TS contracts and 3-locale entries stay aligned", () => {
  const runtimeErrorSrc = readSource("crates/nioh3-runtime/src/error.rs");
  const rustCodes = [...new Set([...runtimeErrorSrc.matchAll(/"(PLAYER_RESOURCE_[A-Z0-9_]+)"/g)].map(m => m[1]))].sort();
  assert.equal(rustCodes.length, 18, "Expected 18 closed PLAYER_RESOURCE_* codes in runtime error.rs");

  const publicErrorsSrc = readSource("apps/workshop/public-errors.ts");
  const messageBlock = capture(publicErrorsSrc, /\bconst\s+playerResourceMessages\s*=\s*\{([\s\S]*?)\}\s*as const/g, "playerResourceMessages");
  const tsMessages = [...messageBlock.matchAll(/^\s*(PLAYER_RESOURCE_[A-Z0-9_]+)\s*:\s*"([^"]+)",/gm)];
  assert.deepEqual(tsMessages.map(m => m[1]).sort(), rustCodes, "Workshop playerResourceMessages drifted from Rust PlayerResourceError::code()");

  const ext = JSON.parse(readSource("packages/contracts/player-editor-extension.json")) as {
    definitions: {
      PlayerResourceModuleReason: { enum: string[] };
      PlayerResources: {
        properties: {
          player_resources: {
            properties: {
              modules: {
                properties: {
                  glory: { oneOf: { properties?: { edit_block_reason?: { enum: (string | null)[] } } }[] };
                  clans: {
                    oneOf: {
                      properties?: {
                        current_clan_state?: { enum: string[] };
                        clock_reason?: { enum: (string | null)[] };
                      };
                    }[];
                  };
                };
              };
            };
          };
        };
      };
    };
  };

  const schemaModuleReasons = [...ext.definitions.PlayerResourceModuleReason.enum].sort();
  const gloryAvail = ext.definitions.PlayerResources.properties.player_resources.properties.modules.properties.glory.oneOf.find(
    branch => branch.properties?.edit_block_reason,
  );
  const clansAvail = ext.definitions.PlayerResources.properties.player_resources.properties.modules.properties.clans.oneOf.find(
    branch => branch.properties?.current_clan_state,
  );
  assert.ok(gloryAvail && clansAvail);
  const schemaGloryReasons = gloryAvail.properties!.edit_block_reason!.enum.filter((v): v is string => typeof v === "string").sort();
  const schemaClanStates = [...clansAvail.properties!.current_clan_state!.enum].sort();
  const schemaClockReasons = clansAvail.properties!.clock_reason!.enum.filter((v): v is string => typeof v === "string").sort();

  const modelSrc = readSource("apps/workshop/player-resources-model.ts");
  const tsContractSrc = readSource("packages/contracts/player-editor.ts");
  for (const reason of [...schemaModuleReasons, ...schemaGloryReasons, ...schemaClanStates, ...schemaClockReasons]) {
    assert.ok(tsContractSrc.includes(`"${reason}"`), `packages/contracts/player-editor.ts missing ${reason}`);
    assert.ok(modelSrc.includes(`"${reason}"`), `apps/workshop/player-resources-model.ts missing ${reason}`);
  }

  const tsvRows = readSource("apps/workshop/ui-translations.tsv").split(/\r?\n/).map(row => row.split("\t"));
  const generated = (JSON.parse(readSource("apps/workshop/ui-locales.json")) as { ui: Record<string, string[]> }).ui;
  for (const [, code, zhText] of tsMessages) {
    const matches = tsvRows.filter(row => row[0] === zhText);
    assert.equal(matches.length, 1, `${code} must have exactly one zh-CN entry in ui-translations.tsv`);
    const [, en, ja] = matches[0];
    assert.equal(matches[0].length, 3, `${code} must have 3 columns in ui-translations.tsv`);
    assert.ok(en.trim() && ja.trim() && en !== zhText && ja !== zhText, `${code} must have non-empty en-US and ja-JP translations`);
    assert.deepEqual(generated[zhText], [en, ja], `${code} has stale generated ui-locales.json entry`);
  }
});
