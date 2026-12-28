import assert from "node:assert/strict";
import test from "node:test";
import { readFileSync } from "node:fs";
import { localize, setUiLocale } from "../../workshop/presentation";
import { localizedElement } from "../../workshop/presentation-jsx";
import { noticeContent } from "../../workshop/Notice";
import { formatPlayerResourcesError, playerReceiptDisposition } from "../../workshop/player-resources-model";
import {
  DEFAULT_ERROR_FALLBACK,
  playerResourceMessages,
  titleMutationError,
  previousEquipmentClaim,
  errorText,
  isFailureText,
  isLiveAddLockError,
  isStaleSnapshotError,
  isUserCorrectable,
  publicError,
} from "../../workshop/public-errors";

test("compatibility refusals describe the recovery action for actual host codes", () => {
  for (const code of ["COMPATIBILITY_PLAN_MISMATCH", "COMPATIBILITY_PLAN_EXPIRED"])
    assert.match(publicError(code + ": stale fixture plan"), /重新准备.*新计划/);
  for (const code of ["COMPATIBILITY_BACKUP_REQUIRED", "COMPATIBILITY_BACKUP_UNVERIFIED"])
    assert.match(publicError(code + ": changed fixture source"), /备份.*重试/);
  assert.match(publicError("COMPATIBILITY_AUDIT_FAILED: fixture directory"), /未能安全保存.*重新准备/);
  assert.match(publicError("COUNT_SOURCE_CHANGED: COMPATIBILITY_IDENTITY_CHANGED: expected PID 10, actual PID 20"), /重新连接.*不能直接重试/);
  assert.match(publicError("COMPATIBILITY_RESOURCE_CONTEXT_CHANGED: expected data 2.01, actual game 2.02"), /选择当前运行.*重新打开工作室/);
  assert.match(publicError("COMPATIBILITY_FEATURE_UNSUPPORTED: live_equipment_add"), /不支持这项操作.*功能范围/);
});

test("equipment backup refusals identify the source, copy, and safe recovery", () => {
  const required = publicError("EQUIPMENT_BACKUP_SOURCE_REQUIRED: More than one save was found. Select the current character's SAVEDATA.BIN backup path, then prepare again; no native preview has run.");
  assert.match(required, /发现多个存档.*本次未执行.*准备另一件装备.*目标存档/);
  assert.match(required, /选中当前角色的存档/);
  assert.doesNotMatch(required, /发给开发者|导出反馈/);
  assert.match(publicError("No save was found under D:/fixture; expected <account>/SAVEDATAxx/SAVEDATA.BIN. Create a save in game or restore access to this folder, then prepare again"), /搜索目录.*创建存档.*手动定位/);
  const resume = "Cancel this equipment plan, select the current character save, and prepare again; do not replay an uncertain operation.";
  for (const raw of ["Source save changed during backup", "Source save changed after equipment preparation at D:/source. " + resume, "Source save cannot be read at D:/source: access denied. " + resume]) {
    assert.match(publicError(raw), /源存档.*源文件路径.*结果不明.*不要重复添加/);
  }
  for (const raw of ["Automatic save backup verification failed", "Verified backup changed after equipment preparation at D:/copy. " + resume, "Verified backup cannot be read at D:/copy: access denied. " + resume]) {
    assert.match(publicError(raw), /备份副本.*备份路径.*新的已验证备份.*不要重复添加/);
  }
  for (const raw of ["Equipment save checkpoint is missing backup_path", "Equipment save checkpoint belongs to another operation", "Equipment save checkpoint has an invalid source hash", "Equipment save checkpoint cannot read D:/copy: access denied", "Equipment save checkpoint must be a separate backup file", "A verified save checkpoint is required before equipment preview"]) {
    assert.match(publicError(raw), /缺少有效的备份记录.*具体原因.*当前角色的存档.*不要重复添加/);
  }
  // Keep unrelated file access failures outside the equipment-specific advice.
  assert.doesNotMatch(publicError("IO_ERROR: D:/unrelated: access denied"), /要备份的存档路径/);
});

test("errorText never returns an empty status for a rejection", () => {
  assert.equal(errorText(new Error("推荐等级无法转换。")), "推荐等级无法转换。");
  // Routing retains the discriminator only, never an unrecognized detail.
  assert.equal(errorText("INVALID_REQUEST: displayed level out of range"), "INVALID_REQUEST");
  assert.equal(errorText({ code: "OPERATION_FAILED", message: "profile missing" }), "OPERATION_FAILED");
  assert.equal(errorText({ message: "no code" }), DEFAULT_ERROR_FALLBACK);
  assert.equal(errorText({ detail: 1 }), DEFAULT_ERROR_FALLBACK);
  for (const empty of [undefined, null, "", "  ", new Error(""), {}])
    assert.ok(errorText(empty).length > 0, `fallback for ${String(empty)}`);
  assert.equal(errorText(undefined, "核对失败"), "核对失败");
});

test("duplicate-serial refusals explain themselves instead of asking for the log", () => {
  for (const raw of [
    "Error: OPERATION_FAILED: APPEND_ONLY_REPAIR_REQUIRED: existing scroll generation serials collide",
    "Error: OPERATION_FAILED: Invalid inventory capacity or duplicate serials",
  ]) {
    const text = publicError(raw);
    assert.match(text, /序列号重复/);
    assert.doesNotMatch(text, /复制日志/);
  }
});

test("a rejected native preview says nothing was added", () => {
  const text = publicError(
    "Error: CANDIDATE_REJECTED: Native preview for 15998f73 was rejected after dispatch (child 8ec444b1); " +
      "its container and serial index are proven unchanged and its cleanup is terminal, so recover 8ec444b1 " +
      "(read-only) instead of replaying it: Native builder output differs from reviewed record",
  );
  assert.match(text, /没有添加/);
  assert.doesNotMatch(text, /不要重复添加/);
});

test("a vanished game process asks for the game again", () => {
  assert.match(
    publicError("Error: OPERATION_FAILED: QueryFullProcessImageNameW(28160) failed with error 31"),
    /重新启动/,
  );
});

test("module-snapshot access denial gives the same recovery as process-open denial", () => {
  const denied = "OPERATION_REJECTED: CreateToolhelp32Snapshot(modules, 107352) failed with error 5";
  const recovery = publicError("OPERATION_REJECTED: OpenProcess(107352) failed with error 5");
  for (const raw of [denied, `Error: ${denied}`, JSON.stringify({ code: "OPERATION_REJECTED", message: denied })]) {
    assert.equal(publicError(raw), recovery);
    assert.match(publicError(raw), /系统拒绝访问游戏进程.*可能.*权限级别不同/);
    assert.match(publicError(raw), /如果游戏以管理员身份运行.*以管理员身份重新启动本工具/);
    assert.match(publicError(raw), /也可以关闭游戏的.*设置.*重新启动游戏和本工具.*重试读取/);
    assert.ok(isFailureText(raw));
    assert.doesNotMatch(publicError(raw), /没有.*文件.*权限|游戏已退出|已经修复|已检测到.*权限|必须.*管理员/);
  }
  for (const code of [24, 50, 299]) {
    const raw = `OPERATION_REJECTED: CreateToolhelp32Snapshot(modules, 107352) failed with error ${code}`;
    assert.doesNotMatch(publicError(raw), /管理员/);
    assert.match(publicError(raw), /OPERATION_REJECTED/);
  }
});

test("access-denied translations offer both conditional restart paths", () => {
  const recovery = publicError("OPERATION_REJECTED: OpenProcess(107352) failed with error 5");
  const locales = JSON.parse(readFileSync(new URL("../../workshop/ui-locales.json", import.meta.url), "utf8"));
  const [english, japanese] = locales.ui[recovery];
  assert.match(english, /may have different privilege levels/);
  assert.match(english, /If the game runs as administrator, restart this tool as administrator/);
  assert.match(english, /alternatively, disable the game's.*setting, restart both the game and tool, then retry reading/);
  assert.match(japanese, /権限レベルが異なる可能性/);
  assert.match(japanese, /管理者として実行している場合.*ツールも管理者として再起動/);
  assert.match(japanese, /または.*設定を解除.*ゲームとツールの両方を再起動.*読み取りを再試行/);
});

test("an expired save snapshot asks for a refresh", () => {
  assert.match(
    publicError('Error: {"code":"OPERATION_FAILED","message":"Snapshot expired; refresh inventory"}'),
    /重新读取/,
  );
});

test("a live edit racing a game save says the game saved and asks for a refresh", () => {
  const text = publicError("OPERATION_FAILED: Save changed; refresh inventory");
  assert.match(text, /游戏刚刚存过档.*重新读取/);
  assert.doesNotMatch(text, /OPERATION_FAILED/);
});

test("a thrown Chinese message loses the Error prefix and still reads as a failure", () => {
  assert.equal(publicError("Error: 没有待核对的实时添加。"), "没有待核对的实时添加。");
  assert.ok(isFailureText("Error: 请先选择并读取存档。"));
  assert.ok(!isFailureText("已验证添加 1 / 1 张。"));
  assert.ok(!isFailureText(""));
});

test("an unexplained backend failure names its error code and the way to report it", () => {
  const text = publicError("OPERATION_REJECTED: Unknown operation job");
  assert.match(text, /OPERATION_REJECTED/);
  assert.match(text, /导出反馈文件/);
  assert.ok(isFailureText("OPERATION_REJECTED: Unknown operation job"));
  assert.match(publicError("CATALOG_UNAVAILABLE"), /错误代码：CATALOG_UNAVAILABLE/);
  // Ordinary interface text without Chinese is never rewritten.
  for (const plain of ["R4", "GitHub", "Lv.180", "10030565"]) assert.equal(localize(plain), plain);
});

test("an impossible condition set names the clashing effects and what to change", () => {
  const text = publicError(
    "INVALID_REQUEST: the selected effect combination has no solution in the native generation structure: " +
      "the selected effects 0x2614、0x6CE3 share native category 0x0C, which holds at most 1, but 2 were selected",
  );
  assert.match(text, /“一难的解除时间延长”、“不消耗使役符”/);
  assert.match(text, /最多只有 1 个/);
  assert.match(text, /去掉其中 1 个/);
  assert.doesNotMatch(text, /错误代码/);
  // The shipped worker text without member names still explains itself.
  assert.match(
    publicError(
      "INVALID_REQUEST: the selected effect combination has no solution in the native generation structure: " +
        "the selected effects share native category 0x0C, which holds at most 1, but 2 were selected",
    ),
    /所选词条中有 2 个/,
  );
  assert.match(
    publicError(
      "INVALID_REQUEST: the selected effect combination has no solution in the native generation structure: " +
        "0x2614 and 0x6CE3 belong to native conflict groups and cannot appear together",
    ),
    /互相冲突/,
  );
  // PC 3.0.x conflict wording interpolates active catalog names instead of raw 0xXXXX.
  const pc3Conflict = publicError(
    "the selected effect combination has no solution in the native generation structure: " +
      "0xAAAA and 0xBBBB belong to native conflict groups and cannot coexist",
    "scroll",
    {
      effectName: (id) => ({ 0xaaaa: "近距离攻击伤害", 0xbbbb: "武技伤害" })[id],
    },
  );
  assert.match(pc3Conflict, /“近距离攻击伤害”、“武技伤害” 在游戏里互相冲突/);
  assert.doesNotMatch(pc3Conflict, /0xAAAA|0xBBBB/);
  // Calamity slot-2 overflow & active special rule conflict also interpolate readable names.
  const calamityText = publicError(
    "the selected effect combination has no solution in the native generation structure: " +
      "the selected effects 0xAAAA、0xBBBB can only appear in Calamity slot 2, which holds at most 1, but 2 were selected",
    "scroll",
    { effectName: (id) => ({ 0xaaaa: "逢魔词条甲", 0xbbbb: "逢魔词条乙" })[id] },
  );
  assert.match(calamityText, /“逢魔词条甲”、“逢魔词条乙” 只能出现在逢魔绘卷的第 2 槽/);
  const ruleText = publicError(
    "the selected effect combination has no solution in the native generation structure: " +
      "special rules 101 and 202 belong to native rule conflict groups and cannot coexist",
    "scroll",
    { ruleName: (k) => ({ 101: "时间限制", 202: "禁止复活" })[k] },
  );
  assert.match(ruleText, /“时间限制”、“禁止复活” 属于相互冲突的特殊规则/);
  assert.match(
    publicError(
      "the selected effect combination has no solution in the native generation structure: " +
        "it needs 4 special rules but a scroll can hold at most 3",
    ),
    /最多只能同时有 3 条特殊规则/,
  );
  assert.ok(
    isUserCorrectable(
      "the selected effect combination has no solution in the native generation structure: " +
        "0xAAAA and 0xBBBB belong to native conflict groups and cannot coexist",
    ),
  );
});

test("save and runtime refusals from the Rust layers read like the Python backend did", () => {
  assert.match(publicError('OPERATION_FAILED: there is no contiguous run of 2 free scroll slots starting at 399'), /400 张/);
  assert.match(publicError('OPERATION_FAILED: C:\\x\\SAVEDATA.BIN changed after the operation was prepared; refresh before committing'), /重新读取/);
  assert.match(publicError('OPERATION_FAILED: exactly one Nioh3.exe must be running, but 2 were found'), /多个《仁王3》/);
  assert.match(publicError('OPERATION_FAILED: OpenProcess(1234) failed with error 5'), /管理员/);
  assert.match(publicError('OPERATION_FAILED: no authentic scroll template is available for playthrough 3'), /模板/);
});
test("rarer Rust refusals keep the explanations the Python backend gave", () => {
  const cases: [string, RegExp][] = [
    ["INVALID_REQUEST: the one-wildcard rarity-5 composition has no legal native path: x", /无法组成一张合法的绘卷/],
    ["INVALID_REQUEST: rarity-5 Grace 0x6553 has no draw-1 preimage: x", /恩宠不会出现/],
    ["SEARCH_BACKEND_UNAVAILABLE: natural: the native seed accelerator refused to run (CudaUnavailable); CPU fallback is disabled", /允许使用 CPU 搜索/],
    ["HOOK_MODIFIED: the hook at 0x1234 was changed by another program; it will not be overwritten", /Cheat Engine/],
    ["HOOK_RESTORE_UNVERIFIED: the temporary override could not be read or restored and the process has not exited (x)", /退出游戏/],
    ["LIVE_ADD_REJECTED: The game has not initialized its player identity yet; try again shortly", /还没有加载好角色/],
    ["COUNT_INSTANCE_UNAVAILABLE: Scroll instance 12 is no longer in the current inventory", /不在当前背包/],
    ["PROCESS_GONE: process 1234 is no longer running", /游戏已退出/],
    ["PROFILE_NOT_APPROVED: PC v2.02 runtime profile is not approved for product use", /尚未支持/],
    ["OPERATION_REJECTED: INVALID_SCROLL_ID: this scroll ID cannot occur in the game", /不是游戏能生成的/],
    // How a failed native search job reached a user (feedback 2026-09-27).
    ["OPERATION_FAILED: PC v2.02 runtime profile is not approved for product use", /尚未支持/],
    ["OPERATION_FAILED: the stored backup manifest failed validation: the manifest does not declare the v2 schema", /旧版本工具创建的备份/],
    ["OPERATION_FAILED: the restore bundle is missing role main", /备份文件不完整/],
    ["OPERATION_FAILED: the recycle-bin move was cancelled", /已取消删除备份/],
    ["WORKER_TIMEOUT: outcome unknown; do not replay writes", /先核对结果/],
    ["UPDATE_CLOSE_BUSY", /安装包已保留/],
    ["UPDATE_HASH_MISMATCH: x", /没有通过校验/],
    ["GAME_EXECUTABLE_NOT_FOUND: no candidate", /没有找到《仁王3》的游戏程序/],
  ];
  for (const [raw, expected] of cases) {
    const text = publicError(raw);
    assert.match(text, expected, raw);
    assert.doesNotMatch(text, /错误代码/, raw);
  }
  // Refusals the player fixes by changing the selection are hints, not failures.
  assert.ok(isUserCorrectable("INVALID_REQUEST: the complete rarity-5 composition has no legal native path: x"));
  assert.ok(isUserCorrectable("INVALID_REQUEST: rarity-5 Grace 0x6553 has no draw-1 preimage: x"));
});

test("character editing refusals are explained in the player's terms", () => {
  const cases: [string, RegExp][] = [
    ["OPERATION_REJECTED: no running process matches Nioh3.exe", /没有检测到正在运行的仁王3/],
    ["OPERATION_REJECTED: inventory chain: character layout: no character is loaded", /还没有读档进入角色/],
    ["OPERATION_REJECTED: character layout: the player object's vtable does not match this build", /游戏没有被改动/],
    ["the game changed a value since it was read; reload and try again", /重新读取/],
    ["The equipment changed in game since it was read; reload and try again", /重新读取/],
    ["the game process changed since the character was read", /游戏已经重启过/],
    ["a written value did not read back as written", /结果不确定/],
    ["OPERATION_REJECTED: Save changed since it was read; reload the character", /存档文件刚刚发生了变化/],
    ["OPERATION_REJECTED: Only occupied equipment slots may be edited", /装备格是空的/],
    ["OPERATION_REJECTED: Nothing to change", /没有需要修改的内容/],
    ["OPERATION_REJECTED: This item never becomes a hell weapon", /不会变成地狱武器/],
    ["OPERATION_REJECTED: A hell weapon has the rarity the character's progress gives it", /改稀有度/],
    ["OPERATION_REJECTED: Choose a hell martial skill this weapon can have at this level", /地狱武技/],
  ];
  for (const [raw, expected] of cases) assert.match(publicError(raw), expected, raw);
});

test("a stale live-add lock names the reset the player can press", () => {
  const raw =
    'OPERATION_FAILED: Another native executor is admitting an operation';
  assert.ok(isLiveAddLockError(raw));
  assert.ok(isFailureText(raw));
  const text = publicError(raw);
  assert.match(text, /重置实时添加状态/);
  assert.doesNotMatch(text, /Another native executor/);
  assert.ok(!isLiveAddLockError("Previous native operation x is unresolved; recover it, never replay"));
  assert.equal(noticeContent({ text: errorText(new Error(raw)) }).liveAddLock, true);
  assert.equal(noticeContent({ text: "Another native executor is admitting an operation.ini" }).liveAddLock, false);
});

test("a save the game wrote after preview is a stale snapshot, not a failure to report", () => {
  for (const raw of [
    '{"code":"OPERATION_FAILED","message":"Save changed after preview; refresh inventory"}',
    "OPERATION_FAILED: Snapshot expired; refresh inventory",
  ]) {
    assert.ok(isStaleSnapshotError(raw));
    assert.match(publicError(raw), /重新读取/);
  }
  assert.ok(!isStaleSnapshotError("Save changed since it was read"));
});

test("refusals the player can clear say which step clears them", () => {
  const cases: [string, RegExp][] = [
    ["Save changed after preparation; no write attempted", /重新读取/],
    ["Hell grade exceeds progress", /进度.*地狱武器/],
    ["Inventory changed between batch items", /停下来/],
    ["Insufficient scroll capacity", /空位/],
    ["Inventory data is not loaded", /进入角色/],
    ["Live addition is not accepted for this game version", /检查更新/],
    ["Live addition requires an idle runtime host", /还没有结束/],
    ["Native candidate expired; generate again", /重新搜索/],
    ["Access is denied. (os error 5)", /权限/],
    ["另一个程序正在使用此文件，进程无法访问。 (os error 32)", /占用/],
  ];
  for (const [raw, expected] of cases)
    for (const form of [
      `Error: ${raw}`,
      JSON.stringify({ code: "OPERATION_FAILED", message: raw }),
    ])
      assert.match(publicError(form), expected, form);
});

test("an unexplained structured failure still reads as a Chinese next step", () => {
  const raw = '{"code":"OPERATION_FAILED","message":"Duplicate full serial index key"}';
  const text = publicError(raw);
  assert.match(text, /^操作没有完成/);
  assert.match(text, /导出反馈文件/);
  assert.ok(isFailureText(raw));
});

test("a live addition the game never answered says that nothing was added and what to check", () => {
  const text = publicError("OPERATION_FAILED: No accepted idle dispatch before timeout");
  assert.match(text, /没有添加任何东西/);
  assert.match(text, /读档进入游戏/);
});

test("Report 11 Section 3 scopes generic errors by subject while preserving the real scroll lock", () => {
  const scopedRows: { raw: string; equipment: RegExp; scroll: RegExp }[] = [
    {
      raw: "INVALID_REQUEST: the one-wildcard rarity-5 composition has no legal native path: x",
      equipment: /合法的装备/,
      scroll: /合法的绘卷/,
    },
    {
      raw: "INVALID_REQUEST: rarity-5 Grace 0x6553 has no draw-1 preimage: x",
      equipment: /这件装备/,
      scroll: /这种绘卷/,
    },
    {
      raw: "COUNT_INSTANCE_UNAVAILABLE: item 12 is no longer in the current inventory",
      equipment: /这件装备已不在当前背包里/,
      scroll: /这张绘卷已不在当前背包里/,
    },
    {
      raw: "COUNT_SOURCE_CHANGED: source changed",
      equipment: /游戏里的装备状态已经变化/,
      scroll: /游戏里的绘卷状态已经变化/,
    },
    {
      raw: "slot 4 is occupied or is not fully zeroed, so it cannot receive a record",
      equipment: /目标装备栏位已被占用/,
      scroll: /目标绘卷栏位已被占用/,
    },
    {
      raw: "no unused serial remains in this save",
      equipment: /新装备的编号已经用尽/,
      scroll: /新绘卷的编号已经用尽/,
    },
    {
      raw: "An existing record changed during verification",
      equipment: /游戏背包里查看装备状态/,
      scroll: /游戏背包里查看绘卷状态/,
    },
    {
      raw: "Saved defined record fields differ from runtime state",
      equipment: /当前装备状态不一致/,
      scroll: /当前绘卷状态不一致/,
    },
    {
      raw: "Native builder output differs from reviewed record",
      equipment: /^装备构造结果未通过核对。请先查看本次添加状态，结果未确认前不要重复添加。$/,
      scroll: /游戏生成的绘卷与预期不一致/,
    },
    {
      raw: "Invalid inventory capacity or duplicate serials",
      equipment: /已有装备的序列号重复/,
      scroll: /已有绘卷的序列号重复/,
    },
  ];
  for (const row of scopedRows) {
    for (const payload of [
      row.raw,
      new Error(`Error: ${row.raw}`),
      JSON.stringify({ code: "OPERATION_FAILED", message: row.raw }),
    ]) {
      const eq = errorText(payload, "equipment");
      assert.match(eq, row.equipment, `equipment: ${String(payload)}`);
      assert.doesNotMatch(eq, /绘卷/, `equipment leaked scroll: ${eq}`);
      const sc = publicError(typeof payload === "string" ? payload : payload.message, "scroll");
      assert.match(sc, row.scroll, `scroll: ${String(payload)}`);
    }
  }
  // Real cross-operation scroll lock stays explicitly about the live scroll addition.
  assert.match(
    errorText("Finish the live scroll addition before editing the character", "equipment"),
    /实时添加绘卷还没结束/,
  );
  // Equipment builder mismatch must never promise no write or immediate retry.
  const eqBuilder = publicError("Native builder output differs from reviewed record", "equipment");
  const handoff = errorText(new Error("CANDIDATE_REJECTED: Native preview for PRIVATE was rejected after dispatch"));
  assert.doesNotMatch(handoff, /PRIVATE/);
  assert.equal(publicError(handoff, "equipment"), eqBuilder);
  assert.doesNotMatch(eqBuilder, /可以直接重试|没有添加/);
});

test("B1: unresolved effect IDs and special rule keys never leak raw identifiers in any locale", async () => {
  const { setUiLocale, localize } = await import("../../workshop/presentation");
  // Minimal storage stub for setUiLocale in Node.
  const store = new Map<string, string>();
  Object.defineProperty(globalThis, "localStorage", {
    configurable: true,
    value: {
      getItem: (k: string) => store.get(k) ?? null,
      setItem: (k: string, v: string) => { store.set(k, v); },
    },
  });
  Object.defineProperty(globalThis, "document", {
    configurable: true,
    value: { documentElement: { lang: "zh-CN" } },
  });

  const knownRuleNames = { ruleName: (k: number) => ({ 101: "时间限制", 202: "禁止复活" })[k] };
  const rawKnownRule =
    "QUERY_INFEASIBLE: the selected effect combination has no solution in the native generation structure: " +
    "special rules 101 and 202 belong to native rule conflict groups and cannot coexist";
  const rawUnknownRule =
    "QUERY_INFEASIBLE: the selected effect combination has no solution in the native generation structure: " +
    "special rules 99991 and 99992 belong to native rule conflict groups and cannot coexist";
  const rawUnknownSingleRule =
    "QUERY_INFEASIBLE: the selected effect combination has no solution in the native generation structure: " +
    "special rule 88881 cannot appear for this scroll type and revision";
  const rawUnknownEffect =
    "QUERY_INFEASIBLE: the selected effect combination has no solution in the native generation structure: " +
    "0xDEAD and 0xBEEF belong to native conflict groups and cannot coexist";
  const rawCalamitySlots =
    "QUERY_INFEASIBLE: the selected effect combination has no solution in the native generation structure: " +
    "it needs 5 non-special ordinary slots but Calamity reserves slot 2 for a Path effect, leaving only 4";

  assert.ok(isUserCorrectable("QUERY_INFEASIBLE"));
  assert.ok(isUserCorrectable(rawUnknownRule));

  const expectations: Record<"zh-CN" | "en-US" | "ja-JP", { known: RegExp; unknownRule: RegExp; unknownEffect: RegExp; calamity: RegExp }> = {
    "zh-CN": {
      known: /“时间限制”、“禁止复活”/,
      unknownRule: /某条特殊规则/,
      unknownEffect: /某个词条/,
      calamity: /逢魔绘卷的第 2 槽固定为道词条/,
    },
    "en-US": {
      known: /conflict|special rules/i,
      unknownRule: /a special rule/,
      unknownEffect: /an effect/,
      calamity: /Calamity Scroll slot 2 is reserved for a Path effect/,
    },
    "ja-JP": {
      known: /特殊ルール/,
      unknownRule: /ある特殊ルール/,
      unknownEffect: /ある特殊効果/,
      calamity: /逢魔絵巻の2枠目は道効果に固定されているため/,
    },
  };

  for (const locale of ["zh-CN", "en-US", "ja-JP"] as const) {
    setUiLocale(locale);
    const exp = expectations[locale];
    // Immediate start rejection with shared ErrorNameContext resolves known rules cleanly.
    const resolved = localize(publicError(rawKnownRule, "scroll", knownRuleNames));
    assert.match(resolved, exp.known, `${locale} known rule`);
    assert.doesNotMatch(resolved, /规则 #|Rule #|ルール #|\b101\b|\b202\b/, `${locale} known rule leaked id`);

    // Delayed preflight and immediate start rejection with unknown keys use generic nouns only.
    for (const raw of [rawUnknownRule, rawUnknownSingleRule]) {
      const text = localize(publicError(raw, "scroll", knownRuleNames));
      assert.match(text, exp.unknownRule, `${locale} unknown rule: ${raw}`);
      assert.doesNotMatch(text, /规则 #|Rule #|ルール #|99991|99992|88881/, `${locale} unknown rule leaked id: ${text}`);
    }
    const effectText = localize(publicError(rawUnknownEffect, "scroll", {}));
    assert.match(effectText, exp.unknownEffect, `${locale} unknown effect`);
    assert.doesNotMatch(effectText, /0xDEAD|0xBEEF/i, `${locale} unknown effect leaked hex: ${effectText}`);

    const calamityText = localize(publicError(rawCalamitySlots, "scroll", {}));
    assert.match(calamityText, exp.calamity, `${locale} calamity slot 2`);
  }
  setUiLocale("zh-CN");
  const mainSource = readFileSync(new URL("../../workshop/main.tsx", import.meta.url), "utf8");
  assert.match(mainSource, /<Notice text=\{status\} names=\{errorNameContext\} \/>/);
  assert.match(mainSource, /publicError\(reason, "scroll", errorNameContext\)/);
});

test("all 7 structured scroll_completion_predict errors localize cleanly in all three locales", async () => {
  const { localize, setUiLocale } = await import("../../workshop/presentation");
  const samples = [
    { raw: "slot 3: occupied slot after empty slot", expectSlot: "4" },
    { raw: "slot 2: invalid effect id 0x0", expectSlot: "3" },
    { raw: "slot 1: unsupported effect id 0xdead", expectSlot: "2" },
    { raw: "slot 2: unknown effect id 57005", expectSlot: "3" },
    { raw: "slot 3: roll out of range (101)", expectSlot: "4", expectNum: "101" },
    { raw: "slot 2: category out of range (32)", expectSlot: "3", expectNum: "32" },
    { raw: "empty scroll" },
  ];

  for (const locale of ["zh-CN", "en-US", "ja-JP"] as const) {
    setUiLocale(locale);
    for (const sample of samples) {
      const fromRaw = localize(sample.raw);
      const fromPublic = localize(publicError(sample.raw));
      assert.equal(fromPublic, fromRaw, `${locale} double-wrap mismatch for ${sample.raw}`);
      if (sample.expectSlot) {
        assert.ok(fromRaw.includes(sample.expectSlot), `${locale} missing 1-based slot ${sample.expectSlot}: ${fromRaw}`);
      }
      if (sample.expectNum) {
        assert.ok(fromRaw.includes(sample.expectNum), `${locale} missing numeric ${sample.expectNum}: ${fromRaw}`);
      }
      assert.doesNotMatch(fromRaw, /^slot \d+:|0x[0-9a-f]+|57005|\bempty scroll$/i,
        `${locale} leaked raw internal string: ${fromRaw}`);
      if (locale !== "en-US") {
        assert.doesNotMatch(fromRaw, /occupied slot|invalid effect|unsupported effect|unknown effect|out of range|empty scroll/i,
          `${locale} leaked English internal phrase: ${fromRaw}`);
      }
      if (locale === "zh-CN") {
        assert.match(fromRaw, /[\u4e00-\u9fff]/, `zh-CN expected Chinese: ${fromRaw}`);
      }
      if (locale === "en-US") {
        assert.doesNotMatch(fromRaw, /[\u4e00-\u9fff]/, `en-US leaked Han: ${fromRaw}`);
      }
      if (locale === "ja-JP") {
        assert.match(fromRaw, /[\u3040-\u30ff\u4e00-\u9fff]/, `ja-JP expected Japanese: ${fromRaw}`);
      }
    }
  }
  setUiLocale("zh-CN");
});

test("Issue #76: executable hash mismatch maps to actionable 3-locale guidance", async () => {
  const { localize, setUiLocale } = await import("../../workshop/presentation");
  for (const raw of [
    "OPERATION_FAILED: PC 3.00.01 executable hash mismatch",
    "OPERATION_FAILED: PC 3.1.1.0 executable hash mismatch",
    "Error: executable hash mismatch",
  ]) {
    const zh = publicError(raw);
    assert.match(zh, /Nioh 3 Studio.*Steam/);
    assert.doesNotMatch(zh, /OPERATION_FAILED|错误代码/);
    assert.ok(isFailureText(raw));

    setUiLocale("zh-CN");
    assert.equal(localize(zh), zh);
    setUiLocale("en-US");
    const en = localize(zh);
    assert.match(en, /Update Nioh 3 Studio.*verify game files in Steam/i);
    assert.doesNotMatch(en, /[\u4e00-\u9fff]/);
    setUiLocale("ja-JP");
    const ja = localize(zh);
    assert.match(ja, /Nioh 3 Studio.*Steam/);
  }
  setUiLocale("zh-CN");
});

test("missing-process regex preserves all UI copy keys including renodx-nioh3 guidance", () => {
  const step3 = "3. 或直接使用下方按钮导入本地 ReShade64.dll 与 renodx-nioh3-sdr.addon64，完成后点击「重新检测」。";
  assert.equal(publicError(step3), step3);

  const lines = readFileSync(new URL("../../workshop/ui-translations.tsv", import.meta.url), "utf8").split(/\r?\n/);
  let checked = 0;
  for (const line of lines) {
    if (!line || line.startsWith("#")) continue;
    const [zh] = line.split("\t");
    if (!zh) continue;
    assert.equal(publicError(zh), zh, `publicError() altered UI key: ${zh}`);
    checked += 1;
  }
  assert.ok(checked > 3000, `Expected >3000 UI translation keys, checked ${checked}`);

  for (const raw of [
    "No running Nioh3 process",
    "No Nioh3.exe process",
    "Game is not running",
    "process not found",
  ]) {
    assert.equal(publicError(raw), "请先启动游戏并进入角色存档。", `Expected missing-process guidance for: ${raw}`);
  }
});

test("unknown mixed-script failures never expose exceptions, quoted codes or identifiers", () => {
  const privateText = "CANARY_STATE: 状态異常 0xDEADBEEF C:\\Users\\PRIVATE\\cache\nPLAYER_RESOURCE_OPEN_DENIED";
  const fallback = publicError(undefined);
  for (const input of [privateText, "Error: " + privateText, new Error(privateText),
    { code: "CANARY_STATE", message: privateText }, JSON.stringify({ code: "CANARY_STATE", message: privateText }),
    { code: "CANARY_STATE", message: "PLAYER_RESOURCE_OPEN_DENIED" },
    "未知异常 busy 0xDEADBEEF", "前回 uncertain", "UPDATE_PRIVATE_CANARY", "CHECKPOINT_PRIVATE_CANARY",
    { message: privateText }, { privateText }, ["查询失败", privateText], new Error("未知异常"),
    "Error: GAME_X: C:/Users/示例/cache", "PLAYER_RESOURCE_AMBIGUOUS_PROCESS_OLD",
    "VISUAL_NETWORK_FAILED_OLD", "PLAYER_RESOURCE_PROCESS_ABSENT.txt", "Error: 状态異常\n0xDEADBEEF"]) {
    assert.equal(publicError(input), fallback);
    assert.equal(errorText(input, ""), "");
    assert.equal(errorText(input), DEFAULT_ERROR_FALLBACK);
    for (const locale of ["zh-CN", "en-US", "ja-JP"] as const) {
      setUiLocale(locale);
      const player = formatPlayerResourcesError(input, false);
      assert.equal(player, localize(playerResourceMessages.PLAYER_RESOURCE_UNSUPPORTED));
      const result = noticeContent({ text: player });
      assert.equal(result.display, player);
      assert.equal(result.technical, "");
      assert.doesNotMatch(result.display, /CANARY|PRIVATE|PLAYER_RESOURCE|DEADBEEF|Users|示例/);
      if (locale === "en-US") assert.doesNotMatch(result.display, /[\u3400-\u9fff]/);
    }
  }
  setUiLocale("zh-CN");
  const immediate = noticeContent({ text: "Error: " + privateText, technical: privateText });
  assert.equal(immediate.display, fallback);
  assert.equal(immediate.technical, "");
  for (const error of ["未知异常 0xDEADBEEF", "C:/Users/PRIVATE/错误.log", "拒否\nCANARY"]) {
    assert.equal(noticeContent({ text: error, tone: "error" }).display, fallback);
  }
  assert.equal(noticeContent({ text: errorText(new Error("未知异常")) }).tone, "error");
});

test("search refusal uses the closed code and only the legacy search.start envelope", () => {
  const message = "筛选条件无法提交。请更新应用；若仍出现，请导出反馈文件发给开发者。";
  assert.equal(publicError("SEARCH_INVALID_REQUEST"), message);
  assert.equal(publicError("INVALID_REQUEST: search.start invalid filter"), message);
  assert.notEqual(publicError("INVALID_REQUEST: search.startup"), message);
  assert.notEqual(publicError("INVALID_REQUEST: save.inventory"), message);
  for (const locale of ["zh-CN", "en-US", "ja-JP"] as const) {
    setUiLocale(locale);
    const notice = noticeContent({ text: "SEARCH_INVALID_REQUEST: CANARY" });
    assert.equal(notice.display, localize(message));
    assert.equal(notice.technical, "SEARCH_INVALID_REQUEST");
  }
  setUiLocale("zh-CN");
});

test("player seals admit only exact known causes on matching observations, never pending or edit replies", () => {
  const id = "12345678-aaaa-4bbb-8ccc-123456789abc";
  const seal = { operation_id: id, field: null, clan_id: 0, before: null, after: null, state: "not_applied" } as const;
  for (const error of [null, ...Object.keys(playerResourceMessages)]) {
    const receipt = { ...seal, error };
    assert.equal(playerReceiptDisposition(receipt, id), "sealed");
    assert.equal(playerReceiptDisposition(receipt, id, undefined, "edit"), "mismatch");
    for (const state of ["verified", "expired", "rejected"] as const)
      assert.equal(playerReceiptDisposition({ ...receipt, state }, id), "mismatch");
    if (error) {
      assert.equal(playerReceiptDisposition({ ...receipt, state: "uncertain" }, id), "mismatch");
      assert.equal(formatPlayerResourcesError(error, true), formatPlayerResourcesError("", true));
    }
  }
  for (const error of ["PLAYER_RESOURCE_REFUSED: canary", "PLAYER_RESOURCE_UNKNOWN", " PLAYER_RESOURCE_REFUSED", "toString"])
    assert.equal(playerReceiptDisposition({ ...seal, error }, id), "mismatch");
});

test("outer typed codes outrank their details and never lose their operation context", () => {
  for (const code of ["PLAYER_RESOURCE_VALUE_OUT_OF_RANGE", "PLAYER_RESOURCE_OPEN_DENIED",
    "PLAYER_RESOURCE_LAYOUT_UNAVAILABLE", "PLAYER_RESOURCE_PROCESS_ABSENT", "PLAYER_RESOURCE_SNAPSHOT_STALE",
    "PLAYER_RESOURCE_REFUSED", "SEARCH_INVALID_REQUEST", "VISUAL_LOADER_CONFLICT", "VISUAL_NETWORK_FAILED", "SAVE_PRE_INTENT_REFUSED", "SAVE_ACTIVE_REFERENCE", "SAVE_BACKUP_REQUIRED",
    "LOADOUT_ITEM_IN_STORAGE", "TITLE_PROGRESS_UNSUPPORTED", "REQUEST_REJECTED", "PACKAGE_VERIFICATION_FAILED"]) {
    const expected = publicError(code);
    assert.notEqual(expected, publicError(undefined), code);
    for (const message of ["RESOURCE_MISMATCH", "UNSUPPORTED_GAME_VERSION", "empty scroll", "menu busy",
      "other: PLAYER_RESOURCE_UNSUPPORTED", "C:/Users/示例/LOADOUT_STALE.txt"]) {
      for (const input of [`Error: ${code}: ${message}`, new Error(`${code}: ${message}`),
        { code, message }, JSON.stringify({ message, code })]) {
        assert.equal(publicError(input), expected, code);
        assert.equal(publicError(errorText(input)), expected, code);
      }
    }
  }
  assert.equal(publicError({ code: "PLAYER_RESOURCE_REFUSED" }), playerResourceMessages.PLAYER_RESOURCE_REFUSED);
  assert.match(publicError("VISUAL_LOADER_CONFLICT"), /ReShade.ini.*\[ADDON\].*RenoDX/);
  assert.match(publicError("SAVE_ACTIVE_REFERENCE"), /卸下.*魂核.*重新读取/);
  assert.match(publicError("SAVE_PRE_INTENT_REFUSED"), /开始前.*存档未修改/);
  const titleBinding = "TITLE_PROGRESS_UNSUPPORTED: origin=runtime phase=binary_identity game_version=3.1.1.0 reference_match=false";
  assert.match(titleMutationError(titleBinding), /同版本文件不一致/);
  assert.equal(publicError(errorText(titleBinding)), titleMutationError(titleBinding));
  assert.equal(errorText(titleBinding, ""), "TITLE_PROGRESS_UNSUPPORTED");
  assert.match(titleMutationError("TITLE_PROGRESS_UNSUPPORTED"), /不支持修改/);
  assert.match(publicError("TITLE_PROGRESS_UNSUPPORTED"), /3\.0\.2\.0.*3\.1\.1\.0/);
});

test("a refused new equipment request never directs a player to a dismissed record", () => {
  const pending = "Recover the previous equipment addition before preparing another";
  for (const failure of [pending, "EQUIPMENT_ADD_PENDING", "OPERATION_REJECTED: " + pending,
    "OPERATION_FAILED: LIVE_ADD_REJECTED: " + pending]) {
    assert.ok(previousEquipmentClaim(failure));
    const message = publicError(errorText(failure), "equipment");
    assert.match(message, /背包.*重启游戏/);
    assert.doesNotMatch(message, /恢复核对|本次未执行/);
  }
  assert.ok(!previousEquipmentClaim("UNRELATED: " + pending));
  assert.ok(!previousEquipmentClaim(pending + " quoted by another error"));
});

test("typed notices have explicit severity and translate only once in all three locales", () => {
  const rows = JSON.parse(readFileSync(new URL("../../workshop/ui-locales.json", import.meta.url), "utf8")).ui;
  const pending = "操作结果尚未确认，请先核对上次操作，不要重复写入。";
  const title = publicError("TITLE_PROGRESS_UNSUPPORTED");
  const denied = playerResourceMessages.PLAYER_RESOURCE_OPEN_DENIED;
  for (const locale of ["zh-CN", "en-US", "ja-JP"] as const) {
    setUiLocale(locale);
    for (const [source, tone] of [[pending, "warning"], [denied, "error"], [title, "error"],
      ["人物数据已写入并回读核对。请在游戏内确认效果，并正常存档。", "success"]] as const) {
      const expected = locale === "zh-CN" ? source : rows[source][locale === "en-US" ? 0 : 1];
      for (const text of [source, expected]) {
        const notice = noticeContent({ text });
        assert.equal(notice.tone, tone);
        assert.equal(notice.display, expected);
        assert.equal(notice.technical, "");
        const props = localizedElement("p", { title: text, "aria-label": text }, text).props as Record<string, unknown>;
        for (const key of ["children", "title", "aria-label"]) assert.equal(props[key], expected);
      }
      assert.equal(noticeContent({ text: expected, tone: "info" }).tone, "info");
    }
    const player = formatPlayerResourcesError(new Error("NETWORK_CANARY"), true);
    assert.equal(noticeContent({ text: player }).display, localize(pending));
    assert.equal(noticeContent({ text: "PLAYER_RESOURCE_OPEN_DENIED" }).display, localize(denied));
    const alert = localizedElement("p", { role: "alert" }, "PLAYER_RESOURCE_OPEN_DENIED");
    assert.equal((alert.props as {children: string}).children, localize(denied));
    const archive = localize(publicError("PC30001_INVALID_DATA: archive 03 member 351 origin=catalog phase=archive_member"));
    assert.match(archive, /archive 03.*351/);
    assert.equal(noticeContent({ text: archive, tone: "error" }).display, archive);
    if (locale === "en-US") assert.doesNotMatch(archive, /[\u3400-\u9fff]/);
    if (locale === "ja-JP") {
      assert.match(localize(denied), /拒否/);
      assert.match(player, /前に前回/);
      assert.doesNotMatch(localize(player) + localize(denied), /拒いいえ|先頭のに先頭の回/);
    }
    if (locale === "en-US") {
      assert.match(player, /before another write/);
      assert.match(localize(title), /Title progress.*3\.0\.2\.0.*3\.1\.1\.0/);
    }
  }
  setUiLocale("zh-CN");
});

test("consent file identities keep exact spaces, directionality, titles and escaped text", () => {
  const hash = "b".repeat(64);
  for (const locale of ["zh-CN", "en-US", "ja-JP"] as const) {
    setUiLocale(locale);
    for (const file of ["前  否  VISUAL_NETWORK_FAILED.addon64", "MainMenu.ini", "LOADOUT_LAYOUT.txt",
      "C:\\游戏  文件夹\\备份\\PLAYER_RESOURCE_REFUSED.dll", "\\\\server\\安装  前\\Nioh3.exe",
      "renodx-nioh3-sdr.addon64", "前  {否}.addon64"]) {
      assert.equal(localize(file), file);
      assert.equal(noticeContent({ text: file }).display, file);
      const rendered = localizedElement("code", { title: hash }, file).props as Record<string, any>;
      assert.equal(rendered.children, file);
      assert.equal(rendered.title, hash);
      assert.equal(rendered.style.whiteSpace, "pre-wrap");
      assert.equal(rendered.style.unicodeBidi, "isolate");
      assert.equal(rendered.dangerouslySetInnerHTML, undefined);
      assert.equal((localizedElement("p", { title: file }).props as { title: string }).title, file);
    }
    for (const ordinary of ["Busy Bee", "Occupied Shrine", "No changes. Open Nioh3.exe", "RENO_DX_SDR"]) {
      assert.equal(localize(ordinary), ordinary);
      assert.equal(noticeContent({ text: ordinary }).display, ordinary);
    }
    const untrusted = "<b>前  否</b>";
    assert.equal((localizedElement("code", {}, untrusted).props as { children: string }).children, untrusted);
  }
  setUiLocale("zh-CN");
});
