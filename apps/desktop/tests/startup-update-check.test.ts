import test from "node:test";
import assert from "node:assert/strict";
import {
  StartupUpdateCheck,
  type UpdateRequest,
  type UpdateResult,
} from "../../workshop/startup-update-check";

test("startup waits for readiness, checks exactly once, and prompts once", async () => {
  const calls: string[] = [];
  let ready = false;
  let checked = false;
  let prompts = 0;
  const request: UpdateRequest = async ({ action }) => {
    calls.push(action);
    if (action === "check") checked = true;
    const result: UpdateResult = checked
      ? {
          phase: "available",
          version: "0.7.4",
          notes: "Fixture release",
          canApply: true,
        }
      : { phase: "idle", canApply: ready };
    return result;
  };
  const startup = new StartupUpdateCheck(request, () => prompts++);

  await startup.poll("stable");
  assert.deepEqual(calls, ["status"]);
  ready = true;
  await Promise.all([startup.poll("stable"), startup.poll("stable")]);
  await startup.poll("stable");

  assert.equal(calls.filter((action) => action === "check").length, 1);
  assert.equal(prompts, 1);
});

test("a failed startup request remains retryable", async () => {
  let checks = 0;
  const request: UpdateRequest = async ({ action }) => {
    if (action === "status") return { phase: "idle", canApply: true };
    checks++;
    if (checks === 1) throw new Error("UPDATE_STARTUP_PENDING");
    return { phase: "checking", canApply: true };
  };
  const startup = new StartupUpdateCheck(request, () => {
    throw new Error("No prompt expected while checking");
  });

  await assert.rejects(startup.poll("stable"), /UPDATE_STARTUP_PENDING/);
  await startup.poll("stable");
  assert.equal(checks, 2);
});

test("packaged checks remain available when the game cannot start", async () => {
  const calls: unknown[] = [];
  const startup = new StartupUpdateCheck(async (request) => {
    calls.push(request);
    return {
      phase: request.action === "check" ? "checking" : "idle",
      channel: "stable", generation: 4, startup: "handshakeFailed",
      canCheck: true, canDownload: false, canApply: false,
    };
  }, () => assert.fail("no candidate yet"));
  await startup.poll("stable");
  await startup.poll("stable");
  assert.deepEqual(calls, [
    { action: "status", channel: "stable" },
    { action: "check", channel: "stable", generation: 4 },
    { action: "status", channel: "stable" },
  ]);
});

test("late channel replies cannot prompt or replace a newer pending check", async () => {
  let finish!: (value: UpdateResult) => void;
  let prompts = 0;
  let requestCount = 0;
  const startup = new StartupUpdateCheck(async ({ channel }) => {
    requestCount++;
    if (requestCount === 1) return new Promise<UpdateResult>((resolve) => { finish = resolve; });
    return { channel, phase: "current", canApply: true };
  }, () => { prompts++; });
  const late = startup.poll("beta");
  await startup.poll("stable");
  await startup.poll("beta");
  finish({ channel: "beta", phase: "ready", version: "1.2.3-beta.1", canApply: true });
  await late;
  assert.equal(requestCount, 3);
  assert.equal(prompts, 0);
});

test("a different observed selection and a development build never start a background check", async () => {
  let calls = 0;
  const startup = new StartupUpdateCheck(async ({action}) => {
    assert.equal(action, "status");
    return ++calls === 1
      ? { phase: "idle", channel: "beta", canApply: true }
      : { phase: "idle", startup: "development", canCheck: true, canApply: false };
  }, () => assert.fail("no prompt expected"));
  await startup.poll("stable");
  await startup.poll("stable");
  assert.equal(calls, 2);
});
