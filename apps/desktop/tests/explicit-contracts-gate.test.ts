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

// These checks read the declared scopes, not incidental strings in comments,
// fixtures or neighbouring unions. They stay independent of Cargo and tsc.
const playerContract = readSource("packages/contracts/player-editor.ts");
const resourceRuntime = readSource("crates/nioh3-runtime/src/player_resources.rs");
const diagnostics = readSource("apps/desktop/src/invoke-with-diagnostics.ts");
const quoted = (source: string) => [...source.matchAll(/"([^"\r\n]+)"|'([^'\r\n]+)'/g)].map(match => match[1] ?? match[2]);
const compact = (source: string) => source.replace(/\/\/[^\r\n]*|\/\*[\s\S]*?\*\/|\s+/g, "");

function sameMembers(label: string, expected: string[], actual: string[]) {
  assert.ok(expected.length > 0 && new Set(expected).size === expected.length, label + " duplicate/empty baseline");
  assert.deepEqual([...actual].sort(), [...expected].sort(), label + " drift");
}

function rustMethod(source: string, owner: string, method: string) {
  // An owner can have several inherent impls. Balance braces on masked
  // code so comments and strings cannot inject a method or end the scope.
  const code = rustCode(source);
  const impls = [...code.matchAll(new RegExp("\\bimpl\\s+" + owner + "\\s*\\{", "g"))];
  const scopes = impls.map(match => {
    const open = match.index + match[0].length - 1;
    return source.slice(open + 1, macroTreeEnd(code, open));
  });
  return rustCode(rustFunctionBody(scopes.join("\n"), method), true);
}

function tsEnum(source: string, type: string): string[] {
  const body = capture(source, new RegExp("\\btype\\s+" + type + "\\s*=\\s*([^;]+);", "g"), type);
  const union = body.replace(/\/\/[^\r\n]*|\/\*[\s\S]*?\*\//g, "").trim().replace(/^\|/, "").split("|");
  return union.map(entry => {
    const literal = /^(["'])([a-z_]+)\1$/.exec(entry.trim());
    assert.ok(literal, "Invalid " + type + " literal");
    return literal[2];
  });
}

function assertVocabulary(type: string, values: string[], runtime: string, contract: string, model: string[]) {
  const rust = quoted(rustMethod(runtime, type.replace(/^Loadout/, ""), "as_str"));
  sameMembers(type + " Rust", values, rust);
  sameMembers(type + " TS", values, tsEnum(contract, type));
  sameMembers(type + " workshop", values, model);
}

function modelSet(source: string, name: string, type: string) {
  return quoted(capture(source, new RegExp(
    "\\bconst\\s+" + name + "\\b[^=]*=\\s*new\\s+Set\\s*<\\s*" + type +
    "\\s*>\\s*\\(\\s*\\[([^\\]]+)\\]\\s*,?\\s*\\)", "g"), name));
}

function messageTable(source: string, name: string) {
  const body = capture(source, new RegExp(`\\bconst\\s+${name}\\b[^=]*=\\s*\\{([^}]+)\\}`, "g"), name);
  return Object.fromEntries([...body.matchAll(/\b(\w+)\s*:\s*(["'])([^\r\n]*?)\2\s*(?:,|$)/g)].map(m => [m[1], m[3]]));
}

test("scoped vocabulary tolerates quote style, whitespace and split Rust impls", () => {
  const type = "GloryEditBlockReason";
  const expected = ["sequence_mismatch", "mirror_mismatch"];
  const contract = `export type GloryEditBlockReason
    = | 'sequence_mismatch' | "mirror_mismatch" ;
    type Other = "unrelated";`;
  const runtime = `
    impl GloryEditBlockReason { fn unrelated() { let _ = "}"; } }
    impl Other { fn as_str(self) { "unrelated" } }
    impl
      GloryEditBlockReason
    { fn as_str ( self ) -> &'static str {
        match self { Self::SequenceMismatch => "sequence_mismatch",
                     Self::MirrorMismatch => "mirror_mismatch" }
      } }`;
  const model = `const REASONS = new Set < GloryEditBlockReason > (
    [ 'sequence_mismatch', "mirror_mismatch", ],
  );`;
  const members = modelSet(model, "REASONS", type);
  assertVocabulary(type, expected, runtime, contract, members);
  assert.throws(() => tsEnum(contract.replace("sequence_mismatch", "sequence_ mismatch"), type), /literal/);
  assert.throws(() => rustMethod(runtime + runtime, type, "as_str"), /exactly one/);
});

test("scoped vocabulary checks reject missing or extra Rust, schema, TS and model reasons", () => {
  const type = "GloryEditBlockReason";
  const expected = ["sequence_mismatch", "mirror_mismatch"];
  const model = readSource("apps/workshop/player-resources-model.ts");
  const members = modelSet(model, "KNOWN_GLORY_REASONS", type);
  const extra = [...expected, "unexpected_reason"];
  const missing = expected.slice(1);
  for (const wrong of [extra, missing]) {
    assert.throws(() => assertVocabulary(type, wrong, resourceRuntime, playerContract, members), /Rust drift/);
    assert.throws(() => assertVocabulary(type, expected, resourceRuntime, playerContract, wrong), /workshop drift/);
    const fault = playerContract.replace(/\btype\s+GloryEditBlockReason\s*=\s*[^;]+;/, `type ${type} = ${wrong.map(v => JSON.stringify(v)).join(" | ")};`);
    assert.throws(() => assertVocabulary(type, expected, resourceRuntime, fault, members), /TS drift/);
  }
  const rustFault = resourceRuntime.replace(/Self\s*::\s*SequenceMismatch\s*=>\s*"sequence_mismatch"\s*,/,
    '$& Self::Unexpected => "unexpected_reason",');
  assert.throws(() => assertVocabulary(type, expected, rustFault, playerContract, members), /Rust drift/);
});

function assertPlayerPartitions(ext: Record<string, any>, contract: string) {
  const direct = capture(contract, /\btype\s+PlayerEditorDirectResult\s*=\s*([^;]+);/g, "player direct results");
  const jobs = capture(contract, /\binterface\s+PlayerEditorJobResults\s*\{([^}]+)\}/g, "player job results");
  const entries = [...jobs.matchAll(/(["'])([\w.]+)\1\s*:\s*(\w+)\s*;/g)].map(m => [m[2], m[3]]);
  sameMembers("player direct results", ext.direct_results, compact(direct).replace(/^\|/, "").split("|"));
  sameMembers("player job kinds", ext.job_kinds, entries.map(([kind]) => kind));
  assert.deepEqual(Object.fromEntries(entries), ext.job_results, "player job result mapping drift");
  assert.deepEqual(ext.helper_definitions, ["PlayerResourceModuleReason"]);
  const exposed = new Set<string>([...ext.direct_results, ...Object.values(ext.job_results) as string[]]);
  assert.ok(!exposed.has("PlayerResourceModuleReason") && !ext.direct_results.includes("ShuraJadePlan"));
  sameMembers("player definitions", Object.keys(ext.definitions), [...exposed, ...ext.helper_definitions]);
  const requests = ext.requests.map((r: any) => r.properties.method.const) as string[];
  sameMembers("player requests", requests, [...contract.matchAll(/\bmethod\s*:\s*(["'])([\w.]+)\1/g)].map(m => m[2]));
  const directMethods = requests.filter(method => !ext.job_kinds.includes(method));
  const worker = rustMethod(readSource("apps/tauri/src-tauri/src/worker.rs"), "Binding", "new");
  const bound = [...worker.matchAll(/"((?:runtime|save)\.(?:player|prestige|shura_jade|title_progress)_\w+)"(?:\s+if\s+[^=]+)?\s*=>\s*\{?\s*(?:Expected\s*::\s*)?Direct\s*\(\s*"(\w+)"\s*,?\s*\)/g)];
  sameMembers("worker direct methods", directMethods, [...new Set(bound.map(m => m[1]))]);
  const directKeys = (ext.direct_results as string[]).filter(name => name !== "SaveShuraJade")
    .map(name => name === "LiveShuraJade" ? "shura_jade" : ext.definitions[name].required[0]);
  sameMembers("worker direct discriminators", directKeys, bound.map(m => m[2]));
  for (const [, method, key] of bound) {
    const expected = method.split(".")[1].replace(/_status$/, "_edit").replace(/_snapshot$/, "");
    assert.ok(key === expected || (method === "runtime.title_progress_snapshot" && key === "title_progress_review"),
      method + " bound to " + key);
  }
  return entries;
}

test("partitioned results bind each request, worker kind and TS payload in both validators", () => {
  const ext = JSON.parse(readSource("packages/contracts/player-editor-extension.json"));
  const entries = assertPlayerPartitions(ext, playerContract);
  const swapped = { ...ext.job_results, "runtime.player_edit": "PrestigeEdit" };
  assert.throws(() => assertPlayerPartitions({ ...ext, job_results: swapped }, playerContract), /mapping drift/);
  assert.throws(() => assertPlayerPartitions({ ...ext, direct_results: [...ext.direct_results, "ShuraJadePlan"] }, playerContract), /direct results drift/);
  const jobs = readSource("apps/desktop/src/public-operation-jobs.ts");
  const broker = readSource("apps/tauri/src-tauri/src/broker.rs");
  const requirePublic = rustFunctionBody(broker, "require_public");
  const publicBody = capture(requirePublic, /\bconst\s+PUBLIC\s*:\s*&\s*\[\s*&\s*str\s*\]\s*=\s*&\s*\[([\s\S]*?)\]\s*;/g, "broker public jobs");
  const loadout = JSON.parse(readSource("packages/contracts/loadout-extension.json"));
  const allowed = [...ext.job_kinds, ...loadout.job_kinds];
  const scope = /^(?:save|runtime)\.(?:(?:player|prestige|shura_jade|title_progress)_\w+|(?:prepare_)?loadout_\w+)$/;
  sameMembers("broker public jobs", allowed, quoted(publicBody).filter(m => scope.test(m)));
  sameMembers("desktop public jobs", allowed, quoted(jobs).filter(m => scope.test(m)));
  for (const file of [protectedContract, brokerSchemas]) {
    const source = readSource(file);
    const merge = compact(rustFunctionBody(source, "merge_editor_extension"));
    assert.ok(merge.includes('.get("direct_results")') && merge.includes('.get("job_results")'), file);
    assert.ok(merge.includes('direct.is_none()&&extension.get("job_results").is_none()'), file);
    assert.ok(merge.includes('"kind":{"const":kind},"state":{"const":"completed"}') &&
      merge.includes('"then":{"properties":{"result":reference}}'), file);
    const guards = rustCode(rustFunctionBody(source, "bind_protected_jobs"), true);
    const keys = new Map<string, string>();
    for (const [, names, key] of guards.matchAll(/((?:"[\w.]+"\s*\|\s*)*"[\w.]+")\s*=>\s*\{?\s*"(\w+)"/g))
      for (const name of quoted(names)) keys.set(name, key);
    for (const [method, definition] of entries) {
      if (definition === "ShuraJadePlan") {
        assert.match(guards, /m\s*==\s*"save\.shura_jade_prepare"\s*=>\s*"plan_id"/);
      } else {
        const key = definition === "SaveShuraJade" ? "shura_jade" : ext.definitions[definition].required[0];
        assert.equal(keys.get(method), key, file + " " + method);
      }
    }
    assert.match(compact(guards), /"state":\{"const":"completed"\}[\s\S]*"result":\{"type":"object"\},"error":\{"type":"null"\}/);
    assert.match(compact(guards), /"result":\{"type":"null"\}[\s\S]*"failed","cancelled"[\s\S]*"error":\{"type":"object"\}/);
  }
});

function checkPlayerModules(ext: Record<string, any>, contract: string, model: string) {
  const flat = ext.definitions.PlayerResources.properties.player_resources;
  const modules = flat.properties.modules;
  const names = quoted(rustMethod(resourceRuntime, "ResourceModule", "as_str"));
  sameMembers("module names", names, tsEnum(contract, "PlayerResourceModule"));
  sameMembers("module properties", names, Object.keys(modules.properties));
  sameMembers("module required", names, modules.required);
  const scope = ext.requests.find((r: any) => r.properties.method.const === "runtime.player_resources");
  sameMembers("module request", names, scope.properties.params.properties.modules.items.enum);
  const statuses = ["not_requested", "unavailable", "available"];
  const variants = capture(contract, /type PlayerResourceModuleSlice<T>\s*=([\s\S]*?);\s*export type PlayerResourceClanRow/g, "module slice");
  sameMembers("TS module statuses", statuses, quoted(variants));
  assert.match(compact(variants), /\{status:"unavailable";reason_code:PlayerResourceModuleReason\}/);
  assert.match(compact(variants), /\{status:"available";snapshot_id:string\}&T/);
  const rustSlice = rustCode(rustFunctionBody(resourceRuntime, "json_with"), true);
  assert.match(rustSlice, /NotRequested\s*=>\s*json!\(\{\s*"status":\s*"not_requested"/);
  assert.match(rustSlice, /Unavailable\(reason\)[\s\S]*?"status":\s*"unavailable",\s*"reason_code":\s*reason\.as_str\(\)/);
  const available: Record<string, any> = {};
  for (const name of names) {
    const branches = modules.properties[name].oneOf;
    sameMembers(name + " statuses", statuses, branches.map((b: any) => b.properties.status.const));
    const rust = rustMethod(resourceRuntime, name[0].toUpperCase() + name.slice(1) + "Snapshot", "json_module");
    assert.match(rust, /"status":\s*"available"/);
    const fields = [...rust.split('"clan_id"')[0].matchAll(/"(\w+)"\s*:/g)].map(m => m[1]);
    for (const branch of branches) {
      const status = branch.properties.status.const;
      const expected = status === "available" ? fields : status === "unavailable" ? ["status", "reason_code"] : ["status"];
      assert.equal(branch.additionalProperties, false, name);
      sameMembers(name + " " + status + " fields", expected, Object.keys(branch.properties));
      sameMembers(name + " " + status + " required", expected, branch.required);
      if (status === "available") available[name] = branch;
      if (status === "unavailable")
        assert.equal(branch.properties.reason_code.$ref, "#/definitions/PlayerResourceModuleReason");
    }
  }

  const { ingot, glory, clans } = available;
  const clanRow = clans.properties.clans.items;
  const values = (field: any) => field.enum.filter((v: unknown) => v !== null) as string[];
  const groups: [string, string[], string][] = [
    ["PlayerResourceModuleReason", ext.definitions.PlayerResourceModuleReason.enum, "KNOWN_MODULE_REASONS"],
    ["GloryEditBlockReason", values(glory.properties.edit_block_reason), "KNOWN_GLORY_REASONS"],
    ["CurrentClanState", values(clans.properties.current_clan_state), "KNOWN_CURRENT_CLAN_STATES"],
    ["ClockUnavailableReason", values(clans.properties.clock_reason), "KNOWN_CLOCK_REASONS"],
    ["IngotOwnershipReason", values(ingot.properties.ingot_ownership_reason), "KNOWN_INGOT_REASONS"],
  ];
  for (const [type, schema, set] of groups)
    assertVocabulary(type, schema, resourceRuntime, contract, modelSet(model, set, type));
  for (const [type, field] of [
    ["IngotOwnershipState", ingot.properties.ingot_ownership_state],
    ["ClanRowReadOnlyReason", clanRow.properties.read_only_reason],
  ] as const) {
    sameMembers(type + " Rust", values(field), quoted(rustMethod(resourceRuntime, type, "as_str")));
    sameMembers(type + " TS", values(field), tsEnum(contract, type));
  }
  const reasonTokens = quoted(capture(diagnostics, /const knownReasons = new Set\(\[([\s\S]*?)\]\)/g, "diagnostic reasons"));
  sameMembers("diagnostic reasons", [
    ...groups.filter(([name]) => name !== "CurrentClanState").flatMap(([, group]) => group),
    "absent", "record_missing", "blocked", "unknown",
  ], reasonTokens);

  // The flat legacy placeholder may have a null unavailable reason. An
  // available scoped ingot with unknown ownership must carry the reason.
  for (const [shape, unknownReason] of [[flat, ["string", "null"]], [ingot, "string"]] as const) {
    const ownership = shape.oneOf.map(({ properties: p }: any) =>
      [p.ingot_ownership_state.const, p.ingot_owned.const, p.ingot_ownership_reason.type]);
    assert.deepEqual(ownership, [["owned", true, "null"], ["absent", false, "null"], ["unavailable", false, unknownReason]]);
  }
  assert.deepEqual(glory.oneOf.map(({ properties: p }: any) => [p.editable.const, p.edit_block_reason.type]),
    [[true, "null"], [false, "string"]], "glory discriminants");
  assert.deepEqual(clanRow.oneOf.map(({ properties: p }: any) =>
    [p.editable.const, p.rank.type, p.tenure.type, p.read_only_reason.type ?? p.read_only_reason.const]),
    [[true, "integer", "string", "null"], [false, "null", "null", "tenure_clock_unavailable"]]);
  assert.deepEqual(clans.oneOf.map(({ properties: p }: any) =>
    [p.current_clan_state.const ?? p.current_clan_state.enum, p.clock_reason.type,
      p.current_clan_id.const ?? p.current_clan_id.minimum, (p.clans.items ?? p.clans.contains).properties.editable.const]),
    [["unaffiliated", "null", 0, true], [["synced", "record_missing"], "null", 1, true],
      ["tenure_clock_unavailable", "string", 1, false]]);
  const shapes = compact(capture(contract, /export type PlayerResourceClanRow\s*=([\s\S]*?)export interface PlayerResources\b/g, "player discriminants"));
  for (const shape of [
    "editable:true;rank:number;tenure:string;read_only_reason:null",
    "editable:false;rank:null;tenure:null;read_only_reason:ClanRowReadOnlyReason",
    'ingot_owned:true;ingot_ownership_state:"owned";ingot_ownership_reason:null',
    'ingot_owned:false;ingot_ownership_state:"absent";ingot_ownership_reason:null',
    'ingot_owned:false;ingot_ownership_state:"unavailable";ingot_ownership_reason:Reason',
    "editable:true;edit_block_reason:null", "editable:false;edit_block_reason:GloryEditBlockReason",
    'current_clan_state:Exclude<CurrentClanState,"tenure_clock_unavailable">;clock_reason:null',
    'current_clan_state:"tenure_clock_unavailable";clock_reason:ClockUnavailableReason',
  ]) assert.ok(shapes.includes("{" + shape + "}"), "TS discriminant drift: " + shape);

  const host = readSource("crates/nioh3-protected/src/player_resources.rs");
  const states = capture(rustFunctionBody(host, "validate"), /record\["state"\]\.as_str\(\),\s*Some\(([^)]+)\)/g, "player receipt states");
  const receipt = ext.definitions.PlayerEdit.properties.player_edit;
  const tsEdit = capture(contract, /export interface PlayerEdit\s*\{([\s\S]*?)^\}/gm, "player receipt");
  sameMembers("player receipt states Rust", receipt.properties.state.enum, quoted(states));
  sameMembers("player receipt states TS", receipt.properties.state.enum, quoted(capture(tsEdit, /state:\s*([^;]+)/g, "player states")));
  const fields = receipt.properties.field.anyOf[0].enum;
  sameMembers("player field Rust", fields, quoted(rustMethod(resourceRuntime, "ResourceModule", "for_field")));
  sameMembers("player field TS", fields, quoted(capture(tsEdit, /field:\s*([^;]+)/g, "player field")));
  sameMembers("receipt keys", receipt.required, [...rustFunctionBody(host, "public").matchAll(/"(\w+)":r\[/g)].map(m => m[1]));
}

test("module discriminants, nullable reasons and resource receipts agree across the wire", () => {
  const ext = JSON.parse(readSource("packages/contracts/player-editor-extension.json"));
  const model = readSource("apps/workshop/player-resources-model.ts");
  checkPlayerModules(ext, playerContract, model);
  const glory = ext.definitions.PlayerResources.properties.player_resources.properties.modules.properties.glory;
  glory.oneOf.find((b: any) => b.properties.status.const === "available").oneOf[0].properties.edit_block_reason.type = "string";
  assert.throws(() => checkPlayerModules(ext, playerContract, model), /glory discriminants/);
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
  const readLabels = messageTable(errors, "titleReadMessages");
  sameMembers("title read codes", ["TITLE_PROGRESS_UNSUPPORTED", "TITLE_PROGRESS_REFUSED",
    "TITLE_PROGRESS_STALE", "TITLE_PROGRESS_UNAVAILABLE", "TITLE_PROGRESS_SNAPSHOT_EXPECTED"], Object.keys(readLabels));
  const mutation = messageTable(errors, "titleMutationMessages");
  const reasons = messageTable(readSource("apps/workshop/title-progress-model.ts"), "lockReasons");
  const codes = Object.keys(mutation);
  assert.equal(codes.length, 18);
  assert.equal(Object.keys(reasons).length, 11);
  for (const [code, label] of [...Object.entries(readLabels), ...Object.entries(mutation), ...Object.entries(reasons)]) {
    assert.ok(uiLocales[label]?.length === 2 && translations.has([label, ...uiLocales[label]].join("\t")), code);
  }

  const titleRust = rustCode(readSource("crates/nioh3-protected/src/title_progress.rs").split("#[cfg(test)]")[0], true);
  sameMembers("title producer codes", codes,
    [...new Set([...titleRust.matchAll(/"(TITLE_PROGRESS_\w+)"/g)].map(m => m[1]))]);
  const suffixes = capture(playerContract, /type TPError\s*=\s*`TITLE_PROGRESS_\$\{([^}]+)\}`/g, "TPError");
  sameMembers("title TS errors", codes, quoted(suffixes).map(suffix => "TITLE_PROGRESS_" + suffix));
  const title = JSON.parse(readSource("packages/contracts/player-editor-extension.json")).definitions.TitleProgressEdit;
  const branches = title.properties.title_progress_edit.oneOf;
  const states: string[] = [];
  const outcomes: string[] = [];
  for (const branch of branches) {
    const { state, outcome, error } = branch.properties;
    assert.equal(branch.additionalProperties, false);
    sameMembers("title receipt required", Object.keys(branch.properties), branch.required);
    for (const name of state.enum ?? [state.const]) {
      states.push(name);
      if (name === "none" || name === "not_admitted") {
        assert.equal(error, undefined);
        assert.equal(outcome?.const, name === "none" ? undefined : "not_applied");
        continue;
      }
      if (name === "rejected" || name === "uncertain") sameMembers("title " + name + " codes", codes, error.enum);
      else assert.deepEqual(error, { const: null });
      for (const value of outcome.enum ?? [outcome.const]) outcomes.push(name + "/" + value);
    }
  }
  const tsReceipts = playerContract.slice(playerContract.indexOf("type TPReceipt ="));
  sameMembers("title states", states, [...tsReceipts.matchAll(/\bstate:\s*([^;}]+)/g)].flatMap(m => quoted(m[1])));
  const phases = rustMethod(titleRust, "Phase", "fields");
  sameMembers("title outcomes", outcomes, [...phases.matchAll(/=>\s*\("\w+",\s*"(\w+)",\s*(?:None|Some\("(\w+)"\))\)/g)]
    .map(m => m[1] + "/" + (m[2] ?? "null")));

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
  assert.equal(caps.maxItems, 7);
  assert.ok(caps.items.enum.includes("prepare_equip_with_cores"));
  assert.ok(caps.items.enum.includes("prepare_preset"));
  assert.ok(caps.items.enum.includes("prepare_equip"));
  const presetReq = extension.requests.find((r:{properties:{method:{const:string}}}) =>
    r.properties.method.const === "save.prepare_loadout_preset");
  assert.deepEqual(presetReq.properties.params.properties.lock_referenced_items, { const: true });
  assert.equal(presetReq.properties.params.properties.preset_name.maxLength, 32);
  const equipReq = extension.requests.find((r:{properties:{method:{const:string}}}) =>
    r.properties.method.const === "save.prepare_loadout_equip");
  assert.ok(equipReq, "missing save.prepare_loadout_equip request schema");
  assert.deepEqual(equipReq.properties.params.properties.equip_scope.enum, ["equipment_and_scrolls", "equipment_scrolls_and_cores"]);
  const review = extension.definitions.LoadoutReview.properties.loadout_review.properties;
  assert.ok(review.write_readiness.required.includes("equip_all_ready"));
  assert.ok(review.write_readiness.required.includes("equip_all_blockers"));
  assert.equal(review.rows.items.properties.legality.enum.length, 4);
  assert.equal(review.rows.items.properties.legality_reasons.items.enum.length, 18);
  const previews = extension.definitions.LoadoutEquipPlan.properties.preview.properties.loadout_equip.oneOf;
  assert.deepEqual(previews.map((p: any) => p.properties.soul_cores_untouched.const), [true, false]);
  for (const field of ["soul_cores_changed", "prepared_onmyo_written", "serials_consumed", "seen_items_updated"]) {
    assert.ok(previews[1].required.includes(field));
    assert.equal(previews[1].properties[field].maximum, 8);
    assert.ok(!previews[0].properties[field]);
  }
  const worker = ["loadout.rs", "save_app/loadout.rs"].map(path =>
    readSource("crates/nioh3-protected/src/" + path).split(/#\[cfg\(test\)\]\s*mod tests\b/)[0]).join("\n");
  assert.doesNotMatch(rustCode(worker), /\bHostError\s*::\s*(?:r#)?invalid_request\b/, "loadout business rules must never call HostError::invalid_request");
  const codes = new Set([...rustCode(worker, true).matchAll(/"(LOADOUT_[A-Z_]+)"/g)].map(m => m[1]));
  const messages = readSource("apps/workshop/public-errors.ts");
  const locale = JSON.parse(readSource("apps/workshop/ui-locales.json")).ui;
  const labels = new Map(Object.entries(messageTable(messages, "loadoutMessages")));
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
  sameMembers("legality badges", review.rows.items.properties.legality.enum, Object.keys(messageTable(modelSrc, "legalityLabels")));
  sameMembers("legality reasons", review.rows.items.properties.legality_reasons.items.enum, Object.keys(messageTable(modelSrc, "legalityReasons")));
  sameMembers("full equip blockers", review.write_readiness.properties.equip_all_blockers.items.enum,
    [...equipBlockerEnum, ...Object.keys(messageTable(modelSrc, "coreBlockers"))]);
  for (const name of ["legalityLabels", "legalityReasons", "coreBlockers", "shareErrors"]) {
    for (const key of Object.values(messageTable(modelSrc, name))) assert.equal(locale[key]?.filter(Boolean).length, 2, key);
  }
  const contract = readSource("packages/contracts/loadout.ts");
  const domain = readSource("crates/nioh3-domain/src/loadout.rs");
  assertVocabulary("LoadoutPresetBlocker", blockerEnum, domain, contract, Object.keys(messageTable(modelSrc, "presetBlockers")));
  assertVocabulary("LoadoutEquipBlocker", equipBlockerEnum, domain, contract, Object.keys(messageTable(modelSrc, "equipBlockers")));
  const params = capture(contract, /type LoadoutParams\s*=\s*\{([\s\S]*?)^\};/gm, "loadout params");
  const result = capture(contract, /type LoadoutResults\s*=\s*\{([\s\S]*?)^\};/gm, "loadout results");
  sameMembers("loadout requests", extension.job_kinds, extension.requests.map((r: any) => r.properties.method.const));
  sameMembers("loadout methods", extension.job_kinds, [...params.matchAll(/^\s*"([\w.]+)"\s*:/gm)].map(m => m[1]));
  const pairs = [...result.matchAll(/^\s*"([\w.]+)"\s*:\s*(.+);/gm)].map(([, method, shape]) => {
    const wrapper = /^\{\s*(\w+):\s*(\w+)\s*\}$/.exec(shape);
    if (wrapper) {
      assert.deepEqual(extension.definitions[wrapper[2]].required, [wrapper[1]]);
      return [method, wrapper[2]];
    }
    if (shape.startsWith("Preparation<")) {
      const variants = extension.definitions.LoadoutPlan.oneOf;
      sameMembers("loadout preparation kinds", variants.map((v: any) =>
        v.properties.kind.const + "/" + v.properties.preview.properties.loadout.properties.family.const),
      [...shape.matchAll(/Preparation<"(\w+)",\s*"(\w+)">/g)].map(m => m[1] + "/" + m[2]));
      return [method, "LoadoutPlan"];
    }
    return [method, shape];
  });
  assert.deepEqual(Object.fromEntries(pairs), extension.job_results, "loadout result mapping drift");
  const source = extension.definitions.LoadoutIndex.properties.loadout_index;
  assert.equal(source.if.properties.source_kind.const, "runtime");
  assert.deepEqual(source.then.properties.source_sha256, { type: "null" });
  assert.deepEqual(source.then.properties.capabilities.items.not.enum, ["prepare_equip", "prepare_equip_with_cores"]);
  assert.deepEqual(source.else.properties.source_sha256, { type: "string" });
  const index = compact(capture(contract, /type LoadoutIndex\s*=\s*([\s\S]*?)export type LoadoutDetail/g, "loadout index"));
  assert.match(index, /source_kind:"save";source_sha256:string;capabilities:LoadoutCapability\[\]/);
  assert.match(index, /source_kind:"runtime";source_sha256:null;capabilities:Exclude<LoadoutCapability,"prepare_equip"\|"prepare_equip_with_cores">\[\]/);
  assert.doesNotMatch(readSource("apps/workshop/loadout.css"), /#[0-9a-fA-F]{3,8}\b/);
});

test("the local AGENTS.md is untracked", async () => {
  assert.equal((await trackedAgents).stdout, "", "Root AGENTS.md must stay local and gitignored");
});

test("FB-20261225-001: player resource module reasons, error codes, extension schema, TS contracts and 3-locale entries stay aligned", () => {
  const runtimeErrorSrc = readSource("crates/nioh3-runtime/src/error.rs");
  const rustCodes = quoted(rustMethod(runtimeErrorSrc, "PlayerResourceError", "code")).sort();
  assert.equal(rustCodes.length, 18, "Expected 18 closed PLAYER_RESOURCE_* codes in runtime error.rs");

  const publicErrorsSrc = readSource("apps/workshop/public-errors.ts");
  const messageBlock = capture(publicErrorsSrc, /\bconst\s+playerResourceMessages\s*=\s*\{([\s\S]*?)\}\s*as const/g, "playerResourceMessages");
  const tsMessages = [...messageBlock.matchAll(/^\s*(PLAYER_RESOURCE_[A-Z0-9_]+)\s*:\s*"([^"]+)",/gm)];
  assert.deepEqual(tsMessages.map(m => m[1]).sort(), rustCodes, "Workshop playerResourceMessages drifted from Rust PlayerResourceError::code()");

  const clientCodes = quoted(capture(diagnostics, /const diagnosticCodes = new Set\(\[([\s\S]*?)\]\)/g, "diagnostic codes"));
  const storage = rustFunctionBody(readSource("apps/tauri/src-tauri/src/storage.rs"), "safe_code");
  for (const declared of [clientCodes, quoted(storage)])
    sameMembers("player diagnostics", rustCodes, declared.filter(code => code.startsWith("PLAYER_RESOURCE_")));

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
