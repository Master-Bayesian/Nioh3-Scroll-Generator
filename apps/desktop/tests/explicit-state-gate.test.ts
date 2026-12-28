import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { test } from "node:test";
import ts from "typescript";

/**
 * Two booleans in one component describe four states, and nothing says which of
 * them are possible. New lifecycles need one named union instead.
 *
 * Components that already hold several flags are listed by name. The list must
 * match the source exactly: remove a flag here when it is replaced by a union.
 * Add one only for an independent view choice, such as an open panel, that never
 * combines with another flag to decide what the player can do.
 */
const acknowledged: Record<string, string[]> = {
  "AffixForecastHub.tsx:Planner": ["fixedPaint", "extra", "pending", "collapsed", "paintHover"],
  "AffixForecastHub.tsx:Workspace": ["pinned", "pending"],
  "BackupManager.tsx:ConnectedBackups": ["busy", "confirmed", "resignConfirmed", "staleAfterCommit"],
  "CartActions.tsx:DesktopCartActions": ["working", "titleConfirmed", "refreshFailed"],
  "CharacterEditor.tsx:CharacterEditor": ["taskRunning", "modded", "equipmentPinnedOnly", "itemPinnedOnly",
    "liveAddDraft", "titleConfirmed", "follow", "reviewLiveDraft"],
  "CountEditor.tsx:CountEditor": ["checked", "busy"],
  "Editor.tsx:Editor": ["backendBusy", "pinnedOnly", "readingEncounter", "previewFailed"],
  "EquipmentBatchBar.tsx:BatchPanel": ["expanded", "selecting", "hidden"],
  "LiveEquipmentAdd.tsx:LiveEquipmentAdd": ["busy", "confirmed", "dropping"],
  "LoadoutPanel.tsx:LoadoutPanel": ["reading", "exporting", "revealing"],
  "PrestigeEditor.tsx:PrestigeEditor": ["titleLoading", "busy", "resourcesPending"],
  "RuntimeCompatibility.tsx:RuntimeCompatibility": ["open", "busy", "risk", "backed", "closing", "skip"],
  "SoulCoreForecast.tsx:Browser": ["star", "loading"],
  "SoulCoreForecast.tsx:Planner": ["cancelling", "pending"],
  "UniversalEquipmentSearch.tsx:UniversalEquipmentSearch": ["open", "or", "alternatives", "automatic"],
  "Updates.tsx:Updates": ["pending", "temporary"],
  "VisualAddonPanel.tsx:VisualAddonPanel": ["repair", "manualOpen", "download", "copied"],
  "main.tsx:App": ["offerFollow", "playerBusy", "auxiliaryBusy", "showIds", "busy", "allowCpu", "resumeAvailable",
    "starFilterSupported", "nativeConfirmed", "expandedCart", "retainingCurrent", "legacyProfileHint", "betaNoticeOpen"],
};

function componentName(node: ts.Node): string | undefined {
  if (ts.isFunctionDeclaration(node)) return node.name?.text;
  if (ts.isVariableDeclaration(node) && ts.isIdentifier(node.name) && node.initializer) {
    let value = node.initializer;
    // Look through wrappers such as React.memo(function ...).
    while (ts.isCallExpression(value) && value.arguments[0]) value = value.arguments[0];
    if (ts.isArrowFunction(value) || ts.isFunctionExpression(value)) return node.name.text;
  }
  return undefined;
}

function isBooleanState(call: ts.CallExpression): boolean {
  if (!/^(React\.)?useState$/.test(call.expression.getText())) return false;
  if (call.typeArguments?.[0]?.kind === ts.SyntaxKind.BooleanKeyword) return true;
  let initial: ts.Node | undefined = call.arguments[0];
  if (initial && ts.isArrowFunction(initial)) initial = initial.body;
  return initial?.kind === ts.SyntaxKind.TrueKeyword || initial?.kind === ts.SyntaxKind.FalseKeyword;
}

/** Components holding two or more boolean states, with the name of each flag. */
function combinedFlags(file: string, source: string): Record<string, string[]> {
  const flags: Record<string, string[]> = {};
  const visit = (node: ts.Node, owner: string) => {
    const name = componentName(node) ?? owner;
    if (ts.isCallExpression(node) && isBooleanState(node)) {
      const target = ts.isVariableDeclaration(node.parent) ? node.parent.name : undefined;
      const first = target && ts.isArrayBindingPattern(target) ? target.elements[0] : undefined;
      (flags[file + ":" + name] ??= []).push(first?.getText() ?? "unnamed");
    }
    ts.forEachChild(node, child => visit(child, name));
  };
  visit(ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX), "module");
  return Object.fromEntries(Object.entries(flags).filter(([, names]) => names.length > 1));
}

const sorted = (value: Record<string, string[]>) =>
  Object.fromEntries(Object.entries(value).sort(([a], [b]) => a.localeCompare(b)).map(([key, names]) => [key, [...names].sort()]));

test("no component gains an unlisted combination of boolean states", () => {
  const files = readdirSync("apps/workshop").filter(name => name.endsWith(".tsx"));
  assert.ok(files.length > 20, "Workshop sources were not found");
  const found = Object.assign({}, ...files.map(name => combinedFlags(name, readFileSync("apps/workshop/" + name, "utf8"))));
  assert.deepEqual(sorted(found), sorted(acknowledged),
    "Model the lifecycle as one named union. See docs/engineering/EXPLICIT_CONTRACTS_GATE.md");
});

test("the detector separates combined flags from one named state", () => {
  const flags = "function Add(){const [busy,setBusy]=useState(false);const [failed,setFailed]=React.useState<boolean>(initial);}";
  assert.deepEqual(combinedFlags("a.tsx", flags), { "a.tsx:Add": ["busy", "failed"] });
  assert.deepEqual(combinedFlags("a.tsx", "const Add=React.memo(()=>{const [a]=useState(()=>false),[b]=useState(true);});"),
    { "a.tsx:Add": ["a", "b"] });
  assert.deepEqual(combinedFlags("a.tsx", 'function Add(){const [phase,go]=useState<Phase>({kind:"idle"});const [open,show]=useState(false);}'), {});
  assert.deepEqual(combinedFlags("a.tsx", "function A(){const [a]=useState(false);}function B(){const [b]=useState(false);}"), {});
});

test("the desktop host and the worker compile the same reply schema additions", () => {
  // Two copies drifted in #89: the host rejected a valid result and locked the form.
  const shared = /#\[path = "([^"]*contract_extend\.rs)"\]\s*mod contract_extend;\s*use contract_extend::extend;/;
  const worker = readFileSync("crates/nioh3-protected/src/contract.rs", "utf8");
  const host = readFileSync("apps/tauri/src-tauri/src/worker_schemas.rs", "utf8");
  assert.equal(shared.exec(worker)?.[1], "contract_extend.rs");
  assert.equal(shared.exec(host)?.[1], "../../../../crates/nioh3-protected/src/contract_extend.rs");
  for (const source of [worker, host]) assert.doesNotMatch(source, /\bfn extend\s*\(/);
});
