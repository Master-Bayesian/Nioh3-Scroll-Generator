import canaryPackage from "./loadout-canary.json";
import assert from "node:assert/strict";
import test from "node:test";
import { createDiagnosticInvoker, readTraceLine, runtimeBindingMetadata } from "../src/invoke-with-diagnostics";

const storedPrefix = "2026-12-25T00:00:00.000Z [client] ";
function assertStoredLine(line: string) {
  assert.equal(Buffer.byteLength(storedPrefix), 34);
  assert.ok(Buffer.byteLength(storedPrefix + line) <= 299, "oversized persisted client line");
  assert.doesNotMatch(line, /[\r\n]|part=|trace truncated|7656\d{13}/);
}

test("running player checks retain only exact, bounded version and verification evidence", async () => {
  for (const [method, code, phase, version, matched] of [
    ["runtime.prestige_snapshot", "PRESTIGE_UNSUPPORTED", "verify", "3.1.1.0", true],
    ["runtime.prestige_snapshot", "PRESTIGE_UNSUPPORTED", "binary_identity", "3.1.1.0", false],
    ["runtime.title_progress_snapshot", "TITLE_PROGRESS_UNSUPPORTED", "version", "2.0.2.0", true],
    ["runtime.player_resources", "PLAYER_RESOURCE_UNSUPPORTED", "binary_identity", "3.1.1.0", false],
    ["runtime.player_resources", "PLAYER_RESOURCE_UNSUPPORTED", "version", "65535.0.0.65535", false],
    ["runtime.shura_jade_snapshot", "OPERATION_REJECTED: COMPATIBILITY_FEATURE_UNSUPPORTED", "binary_identity", "3.1.1.0", false],
  ] as const) {
    const logs: string[] = [];
    const fields = `origin=runtime phase=${phase} game_version=${version} reference_match=${matched}`;
    const error = Error(`${code}: ${fields}`);
    const invoke = createDiagnosticInvoker(async (channel, value) => {
      if (channel === "review:log") { logs.push(String(value)); return null; }
      throw error;
    });
    await assert.rejects(() => invoke("operations:execute", { method, params: { sha256: "PRIVATE" } }), e => e === error);
    assert.equal(logs.length, 2);
    for (const line of logs) {
      assertStoredLine(line);
      assert.ok(line.includes(fields) && line.includes(code.split(": ").at(-1) ?? code), line);
      assert.doesNotMatch(line, /PRIVATE/);
    }
  }
  const detail = "origin=runtime phase=verify game_version=3.1.1.0 reference_match=true";
  for (const invalid of [
    detail + " file=PRIVATE", detail.replace("3.1", "65536.1"), detail.replace("3.1", "03.1"),
    detail.replace("true", "false"), detail.replace("verify", "binary_identity"),
  ]) assert.equal(runtimeBindingMetadata("PRESTIGE_UNSUPPORTED", invalid), undefined);
  assert.equal(runtimeBindingMetadata("PLAYER_RESOURCE_UNSUPPORTED", detail), undefined);
  assert.equal(runtimeBindingMetadata("READ_FAILED", detail), undefined);
});

test("request failures are logged without replacing the original error or the clipboard", async () => {
  const calls: Array<{ channel: string; value: unknown }> = [];
  const failure = new Error("BROKER_FAILED");
  const invoke = createDiagnosticInvoker(async (channel, value) => {
    calls.push({ channel, value });
    if (channel === "core:start") throw failure;
    return null;
  });
  await assert.rejects(() => invoke("core:start"), (error) => error === failure);
  assert.deepEqual(calls.map(({ channel }) => channel), [
    "review:log",
    "core:start",
    "review:log",
    "review:log",
  ]);
  assert.match(String(calls[0].value), /\[operation\] start/);
  assert.match(String(calls[2].value), /\[operation\] error/);
  assert.match(String(calls[3].value), /\[automatic-failure\]/);
});

test("a failed job payload triggers one automatic capture", async () => {
  const calls: string[] = [];
  const invoke = createDiagnosticInvoker(async (channel) => {
    calls.push(channel);
    return channel === "core:snapshot"
      ? { state: "failed", error: { code: "SEARCH_FAILED", message: "bad" } }
      : null;
  });
  await invoke("core:snapshot");
  await invoke("core:snapshot");
  assert.deepEqual(calls, [
    "core:snapshot",
    "review:log",
    "core:snapshot",
  ]);
});

test("operation traces retain method and job state without raw candidate data", async () => {
  const calls: Array<{ channel: string; value: unknown }> = [];
  const invoke = createDiagnosticInvoker(async (channel, value) => {
    calls.push({ channel, value });
    if (channel === "operations:execute") {
      return { job_id: "job-1", kind: "runtime.live_batch_execute", state: "running", sequence: 2 };
    }
    return null;
  });
  await invoke("operations:execute", {
    method: "runtime.live_batch_execute",
    params: { batch_id: "batch-1", plan_digest: "secret", record_hex: "private" },
  });
  const messages = calls.filter(({ channel }) => channel === "review:log").map(({ value }) => String(value));
  assert.equal(messages.length, 3);
  assert.match(messages[0], /runtime\.live_batch_execute/);
  assert.doesNotMatch(messages.join("\n"), /batch-1|secret|private|plan_digest|record_hex|job-1/);
  assert.match(messages[1], /running/);
  messages.forEach(assertStoredLine);
  assert.match(messages[1], /\[operation-job\]/);
  assert.match(messages[2], /accepted/);
});

test("a finished title edit that stays unsettled records its cause", async () => {
  const logged: string[] = [];
  const edit = { state: "uncertain", error: "TITLE_PROGRESS_READBACK_MISMATCH", owner_binding: "private-owner" };
  const invoke = createDiagnosticInvoker(async (channel, value) => {
    if (channel === "review:log") logged.push(String(value));
    return channel === "operations:snapshot"
      ? { job_id: "j", kind: "runtime.title_progress_edit", state: "completed", sequence: 1, result: { title_progress_edit: edit } }
      : null;
  });
  await invoke("operations:snapshot", { job_id: "j" });
  const line = logged.find((text) => text.includes("[operation-job]"));
  assert.match(line ?? "", /"state":"completed".*"code":"TITLE_PROGRESS_READBACK_MISMATCH"/);
  assert.doesNotMatch(logged.join("\n"), /private-owner/);
});

test("nested business failures trigger capture even in a completed worker job", async () => {
  for (const result of [
    { commit_status: "unknown", operation_id: "save-1", warning: "SAVE_COMMIT_UNCERTAIN" },
    { live_add: { state: "rejected_before_dispatch", operation_id: "live-1" } },
    { live_batch: { state: "partial", batch_id: "batch-1" } },
    { equipment_add: { state: "rejected_before_insertion", operation_id: "private-equipment" } },
  ]) {
    const captured: string[] = [];
    const logged: string[] = [];
    const job = { job_id: "j", state: "completed", result };
    const invoke = createDiagnosticInvoker(async (channel, value) => {
      captured.push(channel);
      if (channel === "review:log") logged.push(String(value));
      return channel === "operations:snapshot" ? job : null;
    });
    assert.equal(await invoke("operations:snapshot"), job);
    assert.equal(logged.filter(line => line.startsWith("[automatic-failure]")).length, 1);
    assert.ok(!captured.includes("review:copy-log"));
    if ("equipment_add" in result) {
      assert.match(logged.join(" "), /"phase":"observe".*EQUIPMENT_ADD_REJECTED/);
      assert.doesNotMatch(logged.join(" "), /private-equipment|runtime\.equipment_add/);
    }
  }
});

test("equipment admission and terminal receipts retain only the action, phase and safe cause", async () => {
  const privateText = "D:/PRIVATE_INPUT/76561198888888888/SAVEDATA.BIN";
  for (const [state, error, expected] of [
    ["uncertain", "Another native executor is admitting an operation", "EQUIPMENT_ADD_BUSY"],
    ["rejected_before_insertion", null, "EQUIPMENT_ADD_REJECTED"],
    ["rejected_before_dispatch", "Equipment preview changed inventory or allocated a serial", "EQUIPMENT_ADD_PREVIEW_CHANGED"],
    ["dispatched_unverified", privateText, "EQUIPMENT_ADD_UNVERIFIED"],
    ["uncertain", privateText, "EQUIPMENT_ADD_UNCERTAIN"],
    ["verified", null, "EQUIPMENT_ADD_SKILL_UNVERIFIED"],
    ["prepared", null, null],
    ["cancelled", null, null],
  ] as const) {
    for (const polled of [true, false]) {
      const lines: string[] = [];
      const method = "runtime.equipment_add_execute";
      const result = { equipment_add: {
        state, error, operation_id: privateText, enhanced_skill_unverified: state === "verified",
        get preview() { throw Error("diagnostics accessed the preview"); },
      }};
      const response = polled ? { job: { job_id: privateText, kind: method, state: "completed", result } } : result;
      const invoke = createDiagnosticInvoker(async (channel, value) => {
        if (channel === "review:log") return lines.push(String(value));
        return response;
      });
      assert.equal(await invoke(polled ? "operations:snapshot" : "operations:execute", polled ? {} : { method }), response);
      const captured = lines.filter(line => line.startsWith("[automatic-failure]"));
      assert.equal(captured.length, expected ? 1 : 0);
      if (expected) {
        assert.ok(captured[0].includes(expected) && captured[0].includes(state));
        assert.match(captured[0], /runtime\.equipment_add_execute.*dispatch/);
        assert.ok(!lines.some(line => line.includes("[operation] accepted")));
      }
      lines.forEach(assertStoredLine);
      assert.doesNotMatch(lines.join("\n"), /PRIVATE_INPUT|SAVEDATA|preview_record|operation_id|native executor/);
    }
  }
});

test("equipment guard errors in jobs and RPC failures never log paths or caller-controlled reasons", async () => {
  for (const [detail, expected] of [
    ["Recover the previous equipment addition before preparing another", "EQUIPMENT_ADD_PENDING"],
    ["Source save changed after equipment preparation at PRIVATE_INPUT", "EQUIPMENT_ADD_SOURCE_CHANGED"],
    ["Verified backup changed after equipment preparation at PRIVATE_INPUT", "EQUIPMENT_ADD_BACKUP_CHANGED"],
    ["EQUIPMENT_ADD_PRIVATE_INPUT: PRIVATE_INPUT", "OPERATION_FAILED"],
  ]) {
    for (const direct of [false, true]) {
      const method = "runtime.equipment_add_prepare";
      const lines: string[] = [];
      const fault = new Error("OPERATION_FAILED: " + detail);
      const invoke = createDiagnosticInvoker(async (channel, value) => {
        if (channel === "review:log") return lines.push(String(value));
        if (direct) throw fault;
        return { job_id: "hidden", kind: method, state: "failed", error: { code: "OPERATION_FAILED", message: detail } };
      });
      const call = invoke("operations:execute", { method });
      if (direct) await assert.rejects(call, error => error === fault);
      else await call;
      const captured = lines.filter(line => line.startsWith("[automatic-failure]"));
      assert.equal(captured.length, 1);
      assert.ok(captured[0].includes(expected) && captured[0].includes('"phase":"prepare"'));
      assert.doesNotMatch(lines.join("\n"), /PRIVATE_INPUT|previous equipment|hidden/);
      lines.forEach(assertStoredLine);
    }
  }
});

test("hung clipboard and log sinks cannot suppress the original error", async () => {
  const failure = new Error("ORIGINAL_WRITE_FAILURE");
  const invoke = createDiagnosticInvoker(async channel => {
    if (channel === "operations:execute") throw failure;
    return new Promise(() => {});
  }, 5);
  await assert.rejects(() => invoke("operations:execute"), error => error === failure);
});

test("diagnostic serialization cannot convert successful execution into failure", async () => {
  const result: any = { job_id: "j", state: "completed", result: { counter: 7n } };
  result.result.circular = result;
  const seen: string[] = [];
  const invoke = createDiagnosticInvoker(async channel => {
    seen.push(channel);
    return channel === "operations:execute" ? result : null;
  });
  assert.equal(await invoke("operations:execute", { counter: 8n }), result);
  assert.equal(seen.filter(c => c === "operations:execute").length, 1);
  assert.ok(!seen.includes("review:copy-log"));
});

test("multibyte diagnostic messages respect the broker UTF-8 byte bound", async () => {
  const logs: string[] = [];
  const invoke = createDiagnosticInvoker(async (channel, value) => {
    if (channel === "review:log") logs.push(String(value));
    return null;
  });
  await invoke("operations:execute", { text: "错".repeat(20_000) });
  assert.ok(logs.length);
  logs.forEach(assertStoredLine);
});

test("all loadout calls, re-review and failed polls log only closed metadata",async()=>{
  const canary = "LOADOUT_PRIVATE_CANARY_710";
  const logs:string[]=[];
  for (const method of ["save.loadout_index","runtime.loadout_index","save.loadout_detail","runtime.loadout_detail",
    "save.loadout_review","save.prepare_loadout_items","save.prepare_loadout_preset","save.prepare_loadout_equip"]) {
    let fail = false;
    const invoke = createDiagnosticInvoker(async(channel,value)=>{
      if (channel==="review:log") return logs.push(String(value));
      if (fail && channel==="operations:execute") throw Error(canary);
      return {job_id:canary,kind:method,state:fail?"failed":"completed",result:{name:canary,preset_name:canary},error:{code:canary,message:canary}};
    });
    const text = JSON.stringify(canaryPackage).replace('"styles":','"styles":'+" ".repeat(900000));
    assert.ok(Buffer.byteLength(text)<1<<20);
    const params = {package:text,source_sha256:canary,choices:[] as string[],review_ref:canary,preset_name:canary,save_id:canary};
    await invoke("operations:execute",{method,params});
    params.choices.push(canary);
    await invoke("operations:execute",{method,params});
    params.package=text.replace("{",'{"private":true,');
    fail=true;
    await assert.rejects(()=>invoke("operations:execute",{method,params}));
    await invoke("operations:snapshot",{job_id:canary});
  }
  assert.equal(logs.length,32);
  const observe = createDiagnosticInvoker(async (channel, value)=>{
    if (channel==="review:log") return logs.push(String(value));
    throw Error(canary);
  });
  await assert.rejects(()=>observe("operations:snapshot",{jobId:canary}));
  assert.match(logs.pop()!,/JOB_OBSERVE_FAILED/);
  for (const line of logs) {
    assert.ok(line.startsWith("[loadout] ") && Buffer.byteLength(line)<=190, `line too long: ${line}`);
    assert.doesNotMatch(line,/CANARY|710427163|source_sha|choices|review_ref|preset_name|part=/);
  }
});

test("review:export-loadout and review:reveal-exported-loadout never leak JSON body, paths, or canary tokens", async () => {
  const canary = "EXPORT_PRIVATE_CANARY_824";
  const secretPath = `C:\\Users\\${canary}\\Documents\\Builds\\secret-loadout.json`;
  const logs: string[] = [];
  const padded = JSON.stringify(canaryPackage).replace('"styles":', '"styles":' + " ".repeat(850_000));
  assert.ok(Buffer.byteLength(padded) < 1 << 20);

  let mode: "saved" | "cancelled" | "export_err" | "reveal_ok" | "reveal_err" = "saved";
  const invoke = createDiagnosticInvoker(async (channel, value) => {
    if (channel === "review:log") {
      logs.push(String(value));
      return null;
    }
    if (channel === "review:export-loadout") {
      if (mode === "export_err") throw new Error(`IO failed at ${secretPath} (${canary})`);
      return mode === "saved" ? { saved: true, path: secretPath } : { saved: false };
    }
    if (channel === "review:reveal-exported-loadout") {
      if (mode === "reveal_err") throw new Error(`EXPORTED_LOADOUT_NOT_FOUND: ${secretPath} (${canary})`);
      return { revealed: true };
    }
    return null;
  });

  const savedRes = await invoke("review:export-loadout", { content: padded, filename: `${canary}.json` });
  assert.deepEqual(savedRes, { saved: true, path: secretPath });

  mode = "cancelled";
  const cancelRes = await invoke("review:export-loadout", { content: padded, filename: `${canary}.json` });
  assert.deepEqual(cancelRes, { saved: false });

  mode = "export_err";
  await assert.rejects(
    () => invoke("review:export-loadout", { content: padded, filename: `${canary}.json` }),
    /EXPORT_PRIVATE_CANARY_824/,
  );

  mode = "reveal_ok";
  assert.deepEqual(await invoke("review:reveal-exported-loadout"), { revealed: true });

  mode = "reveal_err";
  await assert.rejects(
    () => invoke("review:reveal-exported-loadout"),
    /EXPORTED_LOADOUT_NOT_FOUND/,
  );

  assert.equal(logs.length, 5);
  for (const entry of logs) {
    assert.ok(entry.startsWith("[loadout] ") && Buffer.byteLength(entry) <= 190, `line too long: ${entry}`);
    assert.doesNotMatch(entry, /EXPORT_PRIVATE_CANARY_824|710427163|secret-loadout|Documents|nioh3-loadout|styles|part=/);
  }
  assert.match(logs[0], /"saved":true/);
  assert.match(logs[1], /"saved":false/);
  assert.match(logs[2], /"code":"LOADOUT_EXPORT_FAILED"/);
  assert.match(logs[3], /"revealed":true/);
  assert.match(logs[4], /"code":"LOADOUT_REVEAL_FAILED"/);
});

test("player-editor routine snapshots log bounded metadata and bounded errors only", async () => {
  const secret = "PLAYER_EDITOR_PRIVATE_SECRET_999";
  const titles = Array.from({ length: 477 }, (_, index) => ({
    id: 10000 + index,
    category_id: 50152,
    kind: 0,
    key: 800 + (index % 50),
    count: "50",
    threshold: 250,
    acquisition: "unacquired",
    availability: "present",
    editable: true,
    fame: 25,
    detail: secret.repeat(8),
  }));
  const titleReviewPayload = {
    title_progress_review: {
      edit_version: 1,
      snapshot_id: `${secret}-snap`,
      titles,
    },
  };
  assert.ok(Buffer.byteLength(JSON.stringify(titleReviewPayload)) > 100 * 1024);

  const cases: Array<{
    method: string;
    params: Record<string, unknown>;
    response: unknown;
    expectedRows: number | undefined;
  }> = [
    {
      method: "runtime.title_progress_snapshot",
      params: { edit_version: 1, prestige_snapshot_id: secret },
      response: titleReviewPayload,
      expectedRows: 477,
    },
    {
      method: "runtime.title_progress_snapshot",
      params: { legacy_token: secret },
      response: {
        title_progress: {
          snapshot_id: `${secret}-legacy`,
          titles: [{ id: 1, detail: secret }, { id: 2, detail: secret }],
        },
      },
      expectedRows: 2,
    },
    {
      method: "runtime.prestige_snapshot",
      params: { token: secret },
      response: {
        prestige: {
          snapshot_id: `${secret}-prestige`,
          categories: Array.from({ length: 9 }, (_, index) => ({
            category_id: 50000 + index,
            note: secret,
          })),
        },
      },
      expectedRows: 9,
    },
    {
      method: "runtime.player_resources",
      params: { token: secret },
      response: {
        player_resources: {
          snapshot_id: `${secret}-resources`,
          clans: Array.from({ length: 5 }, (_, index) => ({
            clan_id: index + 1,
            label: secret,
          })),
        },
      },
      expectedRows: 5,
    },
    {
      method: "runtime.shura_jade_snapshot",
      params: { token: secret },
      response: {
        shura_jade: {
          snapshot_id: `${secret}-runtime-jade`,
          owner_path: secret,
        },
      },
      expectedRows: undefined,
    },
    {
      method: "save.shura_jade_snapshot",
      params: { save_id: secret },
      response: {
        job_id: "jade-job-1",
        kind: "save.shura_jade_snapshot",
        state: "completed",
        sequence: 1,
        result: {
          shura_jade: {
            snapshot_id: `${secret}-save-jade`,
            owner_path: secret,
          },
        },
      },
      expectedRows: undefined,
    },
  ];

  for (const item of cases) {
    const logs: string[] = [];
    const invoke = createDiagnosticInvoker(async (channel, value) => {
      if (channel === "review:log") {
        logs.push(String(value));
        return null;
      }
      return item.response;
    });
    await invoke("operations:execute", { method: item.method, params: item.params });
    await new Promise(resolve => setImmediate(resolve));

    const accepted = logs.filter(entry => entry.startsWith("[operation] accepted "));
    assert.equal(accepted.length, 1, `expected one accepted line for ${item.method}`);
    assert.equal(logs.some(entry => entry.startsWith("[operation] start ")), false);
    for (const entry of logs) {
      assert.ok(Buffer.byteLength(entry) < 300, `line exceeded 300 bytes for ${item.method}: ${entry}`);
      assert.doesNotMatch(entry, new RegExp(secret));
      assert.ok(!entry.includes("[trace truncated]"));
    }
    const summary = JSON.parse(accepted[0].slice(accepted[0].indexOf("{")));
    assert.equal(summary.method, item.method);
    assert.equal(summary.rows, item.expectedRows);
  }

  // Error paths on routine player-editor reads log bounded error codes only.
  for (const [method, err, expectedCode] of [
    ["runtime.title_progress_snapshot", new Error(`TITLE_PROGRESS_UNSUPPORTED: ${secret}`), "TITLE_PROGRESS_UNSUPPORTED"],
    ["runtime.prestige_snapshot", new Error(`raw private message ${secret}`), "READ_FAILED"],
    ["runtime.player_resources", new Error(`PLAYER_UNAVAILABLE: ${secret}`), "PLAYER_UNAVAILABLE"],
    ["runtime.shura_jade_snapshot", new Error(`JADE_READ_DENIED: ${secret}`), "JADE_READ_DENIED"],
    ["save.shura_jade_snapshot", new Error(`SAVE_LOCKED: ${secret}`), "SAVE_LOCKED"],
  ] as const) {
    const logs: string[] = [];
    const invoke = createDiagnosticInvoker(async (channel, value) => {
      if (channel === "review:log") {
        logs.push(String(value));
        return null;
      }
      throw err;
    });
    await assert.rejects(() => invoke("operations:execute", { method, params: { private: secret } }), error => error === err);
    assert.equal(logs.length, 2, `expected error + automatic-failure lines for ${method}`);
    for (const entry of logs) {
      assert.ok(Buffer.byteLength(entry) < 300, `error line exceeded 300 bytes for ${method}: ${entry}`);
      assert.doesNotMatch(entry, new RegExp(secret));
      assert.ok(!entry.includes("[trace truncated]"));
      assert.ok(entry.includes(expectedCode), `expected ${expectedCode} in ${entry}`);
    }
  }

  // Failed worker job for routine snapshot also stays bounded.
  const failedLogs: string[] = [];
  const invokeFailedJob = createDiagnosticInvoker(async (channel, value) => {
    if (channel === "review:log") {
      failedLogs.push(String(value));
      return null;
    }
    return {
      job_id: "jade-job-fail",
      kind: "save.shura_jade_snapshot",
      state: "failed",
      sequence: 2,
      error: { code: "SAVE_UNREADABLE", message: secret },
    };
  });
  await invokeFailedJob("operations:execute", { method: "save.shura_jade_snapshot", params: { save_id: secret } });
  await new Promise(resolve => setImmediate(resolve));
  assert.ok(failedLogs.some(entry => entry.startsWith("[automatic-failure] ") && entry.includes("SAVE_UNREADABLE")));
  for (const entry of failedLogs) {
    assert.ok(Buffer.byteLength(entry) < 300);
    assert.doesNotMatch(entry, new RegExp(secret));
    assert.ok(!entry.includes("[trace truncated]"));
  }
});

test("runtime.player_resources logs closed modules summary, emits bounded partial-unavailability failure, and preserves typed PLAYER_RESOURCE_* codes", async () => {
  const secret = "PLAYER_RES_SECRET_CANARY_826";
  const snapId = "f".repeat(64);
  const partialLogs: string[] = [];
  const invokePartial = createDiagnosticInvoker(async (channel, value) => {
    if (channel === "review:log") {
      partialLogs.push(String(value));
      return null;
    }
    return {
      player_resources: {
        process_id: 9999,
        process_birth: "133800000000000000",
        snapshot_id: snapId,
        experimental: true,
        ingot: "123456789",
        ingot_max: "9999999999999",
        ingot_owned: false,
        ingot_ownership_state: "unavailable",
        ingot_ownership_reason: "held_framing_mismatch",
        fragments: "987654",
        fragments_max: "999999999",
        glory: "55555",
        glory_max: "2000000000",
        glory_editable: true,
        current_clan_id: 0,
        clans: [],
        modules: {
          ingot: { status: "not_requested" },
          fragments: { status: "not_requested" },
          glory: {
            status: "available",
            snapshot_id: snapId,
            value: "55555",
            max: "2000000000",
            editable: true,
            edit_block_reason: null,
          },
          clans: {
            status: "unavailable",
            reason_code: "current_clan_mirror_mismatch",
          },
        },
      },
    };
  });

  await invokePartial("operations:execute", {
    method: "runtime.player_resources",
    params: { modules: ["glory", "clans"], note: secret },
  });
  await new Promise(resolve => setImmediate(resolve));

  const autoFail = partialLogs.filter(line => line.startsWith("[automatic-failure] "));
  const accepted = partialLogs.filter(line => line.startsWith("[operation] accepted "));
  assert.equal(autoFail.length, 1);
  assert.equal(accepted.length, 1);
  assert.match(autoFail[0], /runtime\.player_resources.*PLAYER_RESOURCE_MODULE_UNAVAILABLE.*clans:unavailable\(current_clan_mirror_mismatch\)/);
  const summary = JSON.parse(accepted[0].slice(accepted[0].indexOf("{")));
  assert.equal(summary.modules, "glory:ok,clans:unavailable(current_clan_mirror_mismatch)");
  for (const entry of partialLogs) {
    assert.ok(Buffer.byteLength(entry) < 300, `line too long: ${entry}`);
    assert.doesNotMatch(entry, new RegExp(`${secret}|${snapId}|55555|123456789|987654`));
  }

  // Healthy degraded sub-states (record_missing, clock unavailable, ingot unavailable, glory blocked) do NOT emit [automatic-failure].
  const degradedLogs: string[] = [];
  const invokeDegraded = createDiagnosticInvoker(async (channel, value) => {
    if (channel === "review:log") {
      degradedLogs.push(String(value));
      return null;
    }
    return {
      player_resources: {
        snapshot_id: snapId,
        clans: [{ clan_id: 3 }],
        modules: {
          ingot: { status: "available", snapshot_id: snapId, ingot_ownership_state: "unavailable", ingot_ownership_reason: "held_framing_mismatch" },
          fragments: { status: "available", snapshot_id: snapId },
          glory: { status: "available", snapshot_id: snapId, editable: false, edit_block_reason: "mirror_mismatch" },
          clans: { status: "available", snapshot_id: snapId, current_clan_state: "tenure_clock_unavailable", clock_reason: "clock_pointer_invalid" },
        },
      },
    };
  });
  await invokeDegraded("operations:execute", { method: "runtime.player_resources", params: {} });
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(degradedLogs.filter(line => line.startsWith("[automatic-failure] ")).length, 0);
  const degradedAccepted = degradedLogs.find(line => line.startsWith("[operation] accepted "));
  assert.ok(degradedAccepted);
  assert.ok(Buffer.byteLength(degradedAccepted) < 300);
  assert.equal(
    JSON.parse(degradedAccepted.slice(degradedAccepted.indexOf("{"))).modules,
    "ingot:ok(held_framing_mismatch),fragments:ok,glory:ok(mirror_mismatch),clans:ok(clock:clock_pointer_invalid)",
  );

  // Typed PLAYER_RESOURCE_* RPC errors preserve exact closed code without secret leaks.
  for (const code of [
    "PLAYER_RESOURCE_CHARACTER_UNLOADED",
    "PLAYER_RESOURCE_PROCESS_ABSENT",
    "PLAYER_RESOURCE_OPEN_DENIED",
  ]) {
    const errLogs: string[] = [];
    const invokeErr = createDiagnosticInvoker(async (channel, value) => {
      if (channel === "review:log") {
        errLogs.push(String(value));
        return null;
      }
      throw new Error(`${code}: secret ${secret} at 0x7ff700001234`);
    });
    await assert.rejects(() => invokeErr("operations:execute", { method: "runtime.player_resources", params: { modules: ["ingot"] } }));
    assert.equal(errLogs.length, 2);
    for (const entry of errLogs) {
      assert.ok(Buffer.byteLength(entry) < 300);
      assert.ok(entry.includes(code), `missing ${code} in ${entry}`);
      assert.doesNotMatch(entry, new RegExp(`${secret}|0x7ff700001234`));
    }
  }

  // Worst-case 4-module all-unavailable response with long reasons stays strictly < 300 B.
  const worstLogs: string[] = [];
  const invokeWorst = createDiagnosticInvoker(async (channel, value) => {
    if (channel === "review:log") {
      worstLogs.push(String(value));
      return null;
    }
    return {
      player_resources: {
        modules: {
          ingot: { status: "unavailable", reason_code: "state_changed_while_reading" },
          fragments: { status: "unavailable", reason_code: "state_changed_while_reading" },
          glory: { status: "unavailable", reason_code: "current_clan_mirror_mismatch" },
          clans: { status: "unavailable", reason_code: "current_clan_mirror_mismatch" },
        },
      },
    };
  });
  await invokeWorst("operations:execute", { method: "runtime.player_resources", params: {} });
  await new Promise(resolve => setImmediate(resolve));
  const worstAccepted = worstLogs.find(line => line.startsWith("[operation] accepted "));
  assert.ok(worstAccepted);
  assert.ok(
    Buffer.byteLength(worstAccepted) < 300,
    `accepted line too long (${Buffer.byteLength(worstAccepted)} B): ${worstAccepted}`,
  );
  worstLogs.forEach(assertStoredLine);
  for (const line of worstLogs) {
    const { modules, omitted = 0 } = JSON.parse(line.slice(line.indexOf("{")));
    const tokens: string[] = modules.split(",");
    assert.equal(tokens.length + omitted, 4);
    for (const token of tokens)
      assert.match(token, /^(?:ingot|fragments|glory|clans):unavailable\((?:state_changed_while_reading|current_clan_mirror_mismatch)\)$/);
  }
});

test("persisted summaries fit large counters and omit only whole unavailable module tokens", () => {
  const names = ["ingot", "fragments", "glory", "clans"];
  const reason = "current_clan_mirror_mismatch";
  const modules = Object.fromEntries(names.map(name => [name, { status: "unavailable", reason_code: reason }]));
  for (const counter of [1_000_000_000, Number.MAX_SAFE_INTEGER]) {
    const line = readTraceLine("operations:execute", counter, "runtime.player_resources", counter,
      { player_resources: { modules, clans: [] } });
    assertStoredLine(line);
    const summary = JSON.parse(line.slice(line.indexOf("{")));
    assert.ok(summary.omitted > 0 && summary.omitted < 4);
    assert.equal(summary.elapsed_ms, counter);
    assert.deepEqual(summary.modules.split(","),
      names.slice(0, 4 - summary.omitted).map(name => `${name}:unavailable(${reason})`));
  }
});

test("a read selects its privacy projection before a swapped write frame or nested receipt", async () => {
  const secret = "WRONG_FRAME_CANARY";
  let inspected = false;
  const receipt = {
    commit_status: "unknown", operation_id: secret, warning: secret,
    get details() { inspected = true; return { hint: secret, test: "x".repeat(10_200) }; },
  };
  const swapped = { job_id: secret, kind: "runtime.player_edit", state: "completed", sequence: 2, result: receipt };
  for (const response of [swapped, { job: swapped }, { result: receipt }, receipt,
    { ...swapped, state: "failed", error: { code: secret, message: secret } },
    { ...swapped, kind: "save.prepare_loadout_equip" }]) {
    const logs: string[] = [];
    const invoke = createDiagnosticInvoker(async (channel, value) => {
      if (channel === "review:log") return logs.push(String(value));
      return response;
    });
    assert.equal(await invoke("operations:execute", { method: "runtime.player_resources", params: {} }), response);
    assert.equal(inspected, false);
    assert.equal(logs.length, 1);
    assert.match(logs[0], /automatic-failure.*runtime\.player_resources.*INVALID_WORKER_RESPONSE/);
    assert.doesNotMatch(logs[0], /WRONG_FRAME|commit_status|details|operation_id|player_edit/);
    logs.forEach(assertStoredLine);
  }
});

test("player methods and polled jobs expose only closed metadata for each receipt outcome", async () => {
  const marker = "PLAYER_PRIVATE_CANARY";
  const account = "7656" + "8".repeat(13);
  const privateText = `C:\\Users\\${marker}\\${account}\\file\n0xDEADBEEF`;
  const params = { operation_id: marker, process_birth: account, snapshot_id: marker, value: "983528975", field: marker };
  for (const method of ["runtime.player_edit", "runtime.player_recover", "runtime.player_status", "runtime.player_resources"]) {
    const logs: string[] = [];
    let response: unknown;
    const invoke = createDiagnosticInvoker(async (channel, value) => {
      if (channel === "review:log") return logs.push(String(value));
      if (response instanceof Error) throw response;
      return response;
    });
    for (const state of ["verified", "not_applied", "rejected", "uncertain", "expired"]) {
      const result = { player_edit: { ...params, state, before: "3486443", after: "4833383",
        error: state === "rejected" ? `PLAYER_RESOURCE_REFUSED: ${privateText}` : null } };
      response = method === "runtime.player_resources"
        ? { player_resources: { ...params, modules: { ingot: { status: "unavailable", reason_code: "private_canary" } } } }
        : method === "runtime.player_status" ? result
        : { job_id: account, kind: method, state: "completed", sequence: 7, result };
      await invoke("operations:execute", { method, params });
      if (method === "runtime.player_edit" || method === "runtime.player_recover") {
        await invoke("operations:snapshot", { jobId: account, role: "runtime" });
        response = { job: { job_id: marker, kind: method, sequence: account, state: "failed",
          error: { code: "PLAYER_RESOURCE_OPEN_DENIED", message: privateText } } };
        await invoke("operations:current", "runtime");
        await invoke("operations:cancel", { jobId: account });
      }
    }
    response = new Error(`WORKER_PIPE_CLOSED: ${privateText}`);
    await assert.rejects(invoke("operations:execute", { method, params }));
    assert.ok(logs.some(line => line.includes("WORKER_PIPE_CLOSED")));
    if (method === "runtime.player_resources") assert.match(logs.join(" "), /ingot:unavailable\(unknown\)/);
    else {
      for (const token of ["verified", "rejected", "uncertain", "PLAYER_RESOURCE_REFUSED"])
        assert.ok(logs.some(line => line.includes(method) && line.includes(token)), token);
      if (method !== "runtime.player_status")
        assert.ok(logs.some(line => line.includes("operations:current") && line.includes("PLAYER_RESOURCE_OPEN_DENIED")));
    }
    for (const line of logs) {
      assertStoredLine(line);
      assert.doesNotMatch(line, /canary|0xDEAD|Users|983528975|3486443|4833383|snapshot_id|process_birth|operation_id|job_id|before|after/i);
    }
  }
});

test("passive player discovery without a pending receipt is not a failed write", async () => {
  const logs: string[] = [];
  const invoke = createDiagnosticInvoker(async (channel, value) => {
    if (channel === "review:log") return logs.push(String(value));
    return { player_edit: { operation_id: null, state: "rejected", field: null,
      clan_id: 0, before: null, after: null, error: null } };
  });
  await invoke("operations:execute", { method: "runtime.player_status", params: {} });
  assert.ok(logs.some(line => /accepted.*"state":"none"/.test(line)));
  assert.ok(!logs.some(line => line.includes("[automatic-failure]")));
  logs.forEach(assertStoredLine);
});

test("visual, startup, methodless and loadout failures keep safe codes without paths or arbitrary tokens", async () => {
  const logs: string[] = [];
  const privatePath = "C:/Users/CANARY/" + "7656" + "9".repeat(13);
  let failure: unknown;
  const invoke = createDiagnosticInvoker(async (channel, value) => {
    if (channel === "review:log") return logs.push(String(value));
    if (failure) throw failure;
    return { game_dir: privatePath, backup: privatePath };
  });
  await invoke("review:visual-addon", { action: "inspect", file: privatePath });
  for (const [channel, input, reason, expected] of [
    ["review:visual-addon", { action: "quick_install", path: privatePath }, new Error(`VISUAL_LOADER_CONFLICT: ${privatePath}`), "VISUAL_LOADER_CONFLICT"],
    ["review:visual-addon", { action: privatePath }, { code: "VISUAL_UNKNOWN_CANARY" }, "REQUEST_REJECTED"],
    ["core:start", { query: privatePath }, { code: "SEARCH_INVALID_REQUEST", message: privatePath }, "SEARCH_INVALID_REQUEST"],
    ["core:catalog", null, `WORKER_START_FAILED: ${privatePath}`, "WORKER_START_FAILED"],
    ["core:handshake", null, "WORKER_START_FAILED: origin=host phase=spawn os_error=5", "origin=host phase=spawn os_error=5"],
    ["core:catalog", null, "PC30001_INVALID_DATA: archive 03 member 351 origin=catalog phase=archive_member", "phase=archive_member member=351"],
    ["core:catalog", null, `WORKER_EXIT_UNKNOWN: origin=CANARY phase=unknown_exit ${privatePath}`, "WORKER_EXIT_UNKNOWN"],
    ["core:restart", null, "PACKAGE_VERIFICATION_FAILED", "PACKAGE_VERIFICATION_FAILED"],
    ["operations:execute", { method: "save.prepare_loadout_equip" }, { code: "LOADOUT_ITEM_IN_STORAGE", message: privatePath }, "LOADOUT_ITEM_IN_STORAGE"],
    ["operations:execute", { method: "save.commit" }, "SAVE_PRE_INTENT_REFUSED: " + privatePath, "SAVE_PRE_INTENT_REFUSED"],
    ["operations:execute", { method: "runtime.player_edit" }, "PLAYER_RESOURCE_PRIVATE_CANARY: secret", "OPERATION_FAILED"],
  ] as const) {
    failure = reason;
    const before = logs.length;
    await assert.rejects(invoke(channel, input), error => error === reason);
    assert.ok(logs.slice(before).some(line => line.includes(expected)), expected);
  }
  assert.match(logs.join(" "), /action=inspect/);
  for (const line of logs) {
    assertStoredLine(line);
    assert.doesNotMatch(line, /Users|CANARY|secret|game_dir|backup/);
  }
});

test("a pending failure capture never consumes another signature or replays a write", async () => {
  const logs: string[] = [];
  let release!: () => void;
  const held = new Promise<void>(resolve => { release = resolve; });
  let began!: () => void;
  const started = new Promise<void>(resolve => { began = resolve; });
  let requests = 0;
  const invoke = createDiagnosticInvoker(async (channel, value) => {
    if (channel === "review:log") {
      logs.push(String(value));
      if (logs.length === 1) { began(); return held; }
      return;
    }
    requests++;
    throw new Error(requests === 1 ? "WORKER_NOT_SENT" : "WORKER_RECONCILIATION_REQUIRED");
  });
  const first = assert.rejects(invoke("core:catalog"), /WORKER_NOT_SENT/);
  await started;
  try {
    await assert.rejects(invoke("core:catalog"), /WORKER_RECONCILIATION_REQUIRED/);
    assert.equal(logs.length, 2);
    assert.match(logs[0], /WORKER_NOT_SENT/);
    assert.match(logs[1], /WORKER_RECONCILIATION_REQUIRED/);
  } finally { release(); }
  await first;
  await assert.rejects(invoke("core:catalog"), /WORKER_RECONCILIATION_REQUIRED/);
  assert.equal(logs.length, 2);
  assert.equal(requests, 3);
});

test("loadout reads retain their own projection label while job observations interleave", async () => {
  const logs:string[]=[];
  const secret = "PRIVATE_SCOPE_7901";
  let pending = 0;
  const invoke = createDiagnosticInvoker(async (channel,value) => {
    if (channel === "review:log") return logs.push(String(value));
    const kind = "save.loadout_detail";
    if (channel === "operations:execute") return {job_id:secret + (++pending), kind, state:"queued"};
    return {job:{kind, job_id:(value as {job_id:string}).job_id, state:"failed",
      error:{code:"LOADOUT_OPT_LINKS",message:secret}}};
  });
  for (const water of [undefined,true]) {
    await invoke("operations:execute",{method:"save.loadout_detail",params:{water,save_id:secret}});
  }
  for (const n of [2,1,2]) await invoke("operations:snapshot",{job_id:secret+n});
  assert.deepEqual(logs.map(line=>JSON.parse(line.slice(line.indexOf("{"))).reader),
    ["detail","optimizer","optimizer","detail","unknown"]);
  assert.match(logs[0],/dispatch/);
  assert.match(logs[2],/observe/);
  assert.match(logs[2],/LOADOUT_OPT_LINKS/);
  for (const line of logs) {
    assert.ok(Buffer.byteLength(line) <= 190);
    assert.ok(!line.includes(secret));
  }
});
