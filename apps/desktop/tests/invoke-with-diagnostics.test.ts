import canaryPackage from "./loadout-canary.json";
import assert from "node:assert/strict";
import test from "node:test";
import { createDiagnosticInvoker } from "../src/invoke-with-diagnostics";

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

test("operation traces retain diagnostic fields including raw candidate data", async () => {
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
  assert.match(messages[0], /batch-1/);
  assert.match(messages.join("\n"), /secret/);
  assert.match(messages.join("\n"), /private/);
  assert.match(messages[1], /\[operation-job\]/);
  assert.match(messages[2], /accepted/);
});

test("nested business failures trigger capture even in a completed worker job", async () => {
  for (const result of [
    { commit_status: "unknown", operation_id: "save-1", warning: "SAVE_COMMIT_UNCERTAIN" },
    { live_add: { state: "rejected_before_dispatch", operation_id: "live-1" } },
    { live_batch: { state: "partial", batch_id: "batch-1" } },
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
  assert.ok(logs.every(value => Buffer.byteLength(value) <= 16_384));
});

test("all loadout calls, re-review and failed polls log only closed metadata",async()=>{
  const canary = "LOADOUT_PRIVATE_CANARY_710";
  const logs:string[]=[];
  for (const method of ["save.loadout_index","runtime.loadout_index","save.loadout_detail","runtime.loadout_detail",
    "save.loadout_review","save.prepare_loadout_items","save.prepare_loadout_preset"]) {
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
  assert.equal(logs.length,28);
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
  assert.match(autoFail[0], /PLAYER_RESOURCE_MODULE_UNAVAILABLE: runtime\.player_resources clans=current_clan_mirror_mismatch/);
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
  assert.ok(JSON.parse(worstAccepted.slice(worstAccepted.indexOf("{"))).modules.endsWith(".."));
});
