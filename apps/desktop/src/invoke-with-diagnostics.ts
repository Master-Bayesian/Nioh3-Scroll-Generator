import { invalidateSessionReads } from "./session-reads";

type Invoke = (channel: string, value?: unknown) => Promise<unknown>;

const REPORTING_CHANNELS = new Set([
  "review:copy-log",
  "review:feedback",
  "review:log",
  "review:copy",
  "review:window",
]);

const TRACED_CHANNELS = new Set([
  "core:start",
  "core:cancel",
  "core:restart",
  "operations:select",
  "operations:prepare-count",
  "operations:prepare-scroll-edit",
  "operations:install",
  "operations:live-add",
  "operations:generate",
  "operations:native-search",
  "operations:capture-grace",
  "operations:bind-cache",
  "operations:execute",
  "operations:cancel",
  "review:prepare-cart",
  "review:update",
]);

const loadoutMethods = new Set(["save.loadout_index","runtime.loadout_index","save.loadout_detail",
  "runtime.loadout_detail","save.loadout_review","save.prepare_loadout_items","save.prepare_loadout_preset","save.prepare_loadout_equip"]);
function loadoutMetadata(method:string, started:number, input:unknown, failed:boolean) {
  const params = (input as {params?:{package?:unknown;choices?:unknown;selected_refs?:unknown}} | null)?.params;
  const refs = params?.choices ?? params?.selected_refs;
  return "[loadout] " + JSON.stringify({method,elapsed_ms:Date.now()-started,
    bytes:typeof params?.package === "string" ? new TextEncoder().encode(params.package).length : 0,
    count:Array.isArray(refs) ? Math.min(30,refs.length) : 0, code:failed ? "LOADOUT_FAILED" : undefined});
}

const routine = /^(save|runtime|search)\.(equipment_affix_search|equipment_rules|equipment_selection|equipment_definitions|effect_values|character(?:_snapshot)?|inventory(?:_snapshot)?|backups|skill_capacity|catalog|equipment_(?:grace_)?seeds|title_progress_snapshot|prestige_snapshot|player_resources|shura_jade_snapshot)$/;
const CLOSED_TOKEN = /^[a-z0-9_]{1,40}$/;
const PLAYER_RESOURCE_MODULES = ["ingot", "fragments", "glory", "clans"] as const;

function safeToken(value: unknown): string | null {
  return typeof value === "string" && CLOSED_TOKEN.test(value) ? value : null;
}

function playerResourceModules(data: Record<string, unknown> | null): Record<string, unknown> | null {
  const resources = data?.player_resources;
  if (!resources || typeof resources !== "object") return null;
  const modules = (resources as Record<string, unknown>).modules;
  return modules && typeof modules === "object" ? (modules as Record<string, unknown>) : null;
}

function playerResourceModulesSummary(data: Record<string, unknown> | null): string | undefined {
  const modules = playerResourceModules(data);
  if (!modules) return undefined;
  const parts: string[] = [];
  for (const name of PLAYER_RESOURCE_MODULES) {
    const raw = modules[name];
    if (!raw || typeof raw !== "object") continue;
    const slice = raw as Record<string, unknown>;
    if (slice.status === "not_requested") continue;
    if (slice.status === "available") {
      if (name === "ingot") {
        if (slice.ingot_ownership_state === "unavailable") {
          parts.push(`ingot:ok(${safeToken(slice.ingot_ownership_reason) ?? "unknown"})`);
        } else if (slice.ingot_ownership_state === "absent") {
          parts.push("ingot:ok(absent)");
        } else {
          parts.push("ingot:ok");
        }
      } else if (name === "glory") {
        if (slice.editable === false) {
          parts.push(`glory:ok(${safeToken(slice.edit_block_reason) ?? "blocked"})`);
        } else {
          parts.push("glory:ok");
        }
      } else if (name === "clans") {
        if (slice.current_clan_state === "record_missing") {
          parts.push("clans:ok(record_missing)");
        } else if (slice.current_clan_state === "tenure_clock_unavailable") {
          parts.push(`clans:ok(clock:${safeToken(slice.clock_reason) ?? "unknown"})`);
        } else {
          parts.push("clans:ok");
        }
      } else {
        parts.push(`${name}:ok`);
      }
    } else if (slice.status === "unavailable") {
      parts.push(`${name}:unavailable(${safeToken(slice.reason_code) ?? "unknown"})`);
    } else {
      parts.push(`${name}:invalid`);
    }
  }
  if (parts.length === 0) return undefined;
  const joined = parts.join(",");
  return joined.length > 120 ? joined.slice(0, 118) + ".." : joined;
}

function playerResourceUnavailableFailure(data: Record<string, unknown> | null): string | null {
  const modules = playerResourceModules(data);
  if (!modules) return null;
  const pairs: string[] = [];
  for (const name of PLAYER_RESOURCE_MODULES) {
    const raw = modules[name];
    if (!raw || typeof raw !== "object") continue;
    const slice = raw as Record<string, unknown>;
    if (slice.status === "unavailable") {
      pairs.push(`${name}=${safeToken(slice.reason_code) ?? "unknown"}`);
    }
  }
  return pairs.length > 0
    ? `PLAYER_RESOURCE_MODULE_UNAVAILABLE: runtime.player_resources ${pairs.join(",")}`
    : null;
}

function readTrace(method: string, elapsed: number, result: unknown) {
  const job = jobFrom(result);
  const data = (job?.result ?? result) as Record<string, unknown> | null;
  const nested = (section: string, field: string) => {
    const value = data?.[section];
    return value && typeof value === "object"
      ? (value as Record<string, unknown>)[field]
      : undefined;
  };
  const rows = [
    ...["slots", "values", "items", "equipment", "backups", "rows", "outcomes", "random_pool"].map(key => data?.[key]),
    nested("title_progress_review", "titles"),
    nested("title_progress", "titles"),
    nested("prestige", "categories"),
    nested("player_resources", "clans"),
  ].find(Array.isArray);
  const modules = method === "runtime.player_resources" ? playerResourceModulesSummary(data) : undefined;
  return {
    method,
    role: method.split(".")[0],
    elapsed_ms: elapsed,
    cache: "bridge",
    rows: rows?.length,
    item: typeof data?.item_id === "number" ? data.item_id : undefined,
    modules,
  };
}

function diagnosticJson(value: unknown): string {
  // Formatting must never prevent a submission or turn success into failure.
  try {
    const json = JSON.stringify(value ?? null);
    const bytes = new TextEncoder().encode(json);
    if (bytes.length <= 14_000) return json;
    let end = 14_000;
    while (end > 0 && (bytes[end] & 0xc0) === 0x80) end--;
    return new TextDecoder().decode(bytes.slice(0, end)) + "...[trace truncated]";
  } catch {
    return "[diagnostic value could not be serialized]";
  }
}

async function bestEffort(action: () => Promise<unknown>, timeoutMs: number): Promise<void> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    await Promise.race([
      Promise.resolve().then(action).then(() => undefined, () => undefined),
      new Promise<void>(resolve => { timer = setTimeout(resolve, timeoutMs); }),
    ]);
  } finally { clearTimeout(timer); }
}

function line(kind: string, channel: string, id: number, value?: unknown): string {
  const summary = value === undefined ? "" : ` ${diagnosticJson(value)}`;
  return `[operation] ${kind} request=${id} channel=${channel}${summary}`;
}

function jobFrom(result: unknown): Record<string, unknown> | null {
  if (!result || typeof result !== "object") return null;
  const value = result as Record<string, unknown> & { job?: unknown };
  if (typeof value.job_id === "string" && typeof value.state === "string") return value;
  if (value.job && typeof value.job === "object") {
    const job = value.job as Record<string, unknown>;
    if (typeof job.job_id === "string" && typeof job.state === "string") return job;
  }
  return null;
}

function readCode(error: unknown) {
  const code = (error as {code?:unknown} | null)?.code;
  return String(code ?? error).match(/^(?:Error: )?([A-Z][A-Z_0-9]{1,63})\b/)?.[1] ?? "READ_FAILED";
}

function operationFailure(result: unknown, read: string | null): string | null {
  const seen = new Set<unknown>();
  const inspect = (input: unknown, depth: number): string | null => {
    if (!input || typeof input !== "object" || seen.has(input) || depth > 4) return null;
    seen.add(input);
    const value = input as Record<string, unknown>;
    if (value.state === "failed") {
      const kind = typeof value.kind === "string" && routine.test(value.kind) ? value.kind : read;
      if (!kind) return diagnosticJson(value.error ?? "Operation failed");
      const phase = (value.progress as {phase?: unknown} | null)?.phase;
      return diagnosticJson({method:kind, code:readCode(value.error),
        phase: phase === "prepare" || phase === "scan" ? phase : "failed",
        sequence: Number.isSafeInteger(value.sequence) ? value.sequence : undefined});
    }
    if (["not_committed", "unknown", "committed_with_warning"].includes(String(value.commit_status)))
      return diagnosticJson({ operation_id: value.operation_id, commit_status: value.commit_status, warning: value.warning, details: value.details });
    if (["uncertain", "rejected_before_dispatch", "partial"].includes(String(value.state)))
      return diagnosticJson({ operation_id: value.operation_id, batch_id: value.batch_id, state: value.state, error: value.error, receipt: value.receipt });
    for (const key of ["job", "result", "live_add", "live_batch"] as const) {
      const failure = inspect(value[key], depth + 1);
      if (failure) return failure;
    }
    return null;
  };
  const direct = inspect(result, 0);
  if (direct) return direct;
  if (read === "runtime.player_resources") {
    const job = jobFrom(result);
    const data = (job?.result ?? result) as Record<string, unknown> | null;
    return playerResourceUnavailableFailure(data);
  }
  return null;
}

/** Add one bounded automatic support capture around a desktop transport. */
export function createDiagnosticInvoker(rawInvoke: Invoke, diagnosticTimeoutMs = 750): Invoke {
  let reporting: Promise<void> | null = null;
  let previousFailure = "";
  let previousFailureAt = 0;
  let requestSequence = 0;
  const jobStates = new Map<string, string>();

  const write = (message: string) => bestEffort(
    () => rawInvoke("review:log", message), diagnosticTimeoutMs,
  );

  const recordJobTransition = async (channel: string, result: unknown) => {
    const job = jobFrom(result);
    if (!job) return;
    const jobId = String(job.job_id);
    const state = String(job.state);
    const signature = state;
    if (jobStates.get(jobId) === signature) return;
    jobStates.set(jobId, signature);
    if (jobStates.size > 64) jobStates.delete(jobStates.keys().next().value!);
    void write(`[operation-job] channel=${channel} ${diagnosticJson({ job_id: jobId.slice(0, 64), state, kind: job.kind, sequence: job.sequence })}`);
  };

  const report = async (channel: string, failure: string) => {
    if (REPORTING_CHANNELS.has(channel)) return;
    const signature = `${channel}:${failure}`;
    const now = Date.now();
    if (signature === previousFailure && now - previousFailureAt < 10_000) return;
    previousFailure = signature;
    previousFailureAt = now;
    if (reporting) return reporting;
    // The failure is written to the rolling log only. The player's clipboard is
    // theirs: a feedback file is exported when they ask for one.
    reporting = write(`[automatic-failure] ${channel}: ${failure}`).finally(() => { reporting = null; });
    return reporting;
  };

  return async (channel: string, value: unknown = null) => {
    const requestId = ++requestSequence;
    const traced = TRACED_CHANNELS.has(channel) && !(channel === "review:update" && (value as { action?: unknown } | null)?.action === "status");
    const method = (value as { method?: unknown } | null)?.method;
    const read = channel==="operations:cancel" ? "job.cancel" :
      typeof method === "string" && routine.test(method) ? method : null;
    const started = Date.now();
    if (typeof method === "string" && /\.(?:commit|recycle_backups|.*_execute|.*_recover|backup|restore|resign)$/.test(method)) invalidateSessionReads();
    // Do not pass even a rejected document or a failed job to generic diagnostics.
    if (channel === "review:export-loadout" || channel === "review:reveal-exported-loadout") {
      const content = (value as { content?: unknown } | null)?.content;
      const bytes = typeof content === "string" ? new TextEncoder().encode(content).length : 0;
      const logExport = (extra: Record<string, unknown>) =>
        write("[loadout] " + JSON.stringify({ channel, elapsed_ms: Date.now() - started, bytes, ...extra }));
      try {
        const result = await rawInvoke(channel, value);
        const res = result as { saved?: unknown; revealed?: unknown } | null;
        await logExport(
          channel === "review:export-loadout"
            ? { saved: res?.saved === true }
            : { revealed: res?.revealed === true },
        );
        return result;
      } catch (error) {
        await logExport({
          code: channel === "review:export-loadout" ? "LOADOUT_EXPORT_FAILED" : "LOADOUT_REVEAL_FAILED",
        });
        throw error;
      }
    }
    if (typeof method === "string" && loadoutMethods.has(method)) {
      try {
        const result = await rawInvoke(channel,value);
        await write(loadoutMetadata(method,started,value,jobFrom(result)?.state === "failed"));
        return result;
      } catch (error) {
        await write(loadoutMetadata(method,started,value,true));
        throw error;
      }
    }
    if (traced && !read) await write(line("start", channel, requestId, value));
    try {
      const result = await rawInvoke(channel, value);
      const job = jobFrom(result);
      if (typeof job?.kind === "string" && loadoutMethods.has(job.kind)) {
        await write(loadoutMetadata(job.kind,started,null,job.state === "failed"));
        return result;
      }
      await recordJobTransition(channel, result);
      const failure = operationFailure(result, read);
      if (failure) await report(channel, failure);
      const partialModuleFailure =
        read === "runtime.player_resources" &&
        typeof failure === "string" &&
        failure.startsWith("PLAYER_RESOURCE_MODULE_UNAVAILABLE:");
      if (!failure || partialModuleFailure) {
        if (traced && read) void write(line("accepted", channel, requestId, readTrace(read, Date.now() - started, result)));
        else if (traced) await write(line("accepted", channel, requestId, result));
      }
      return result;
    } catch (error) {
      const routineFailure = read ?? (["operations:snapshot","operations:current"].includes(channel) ? "job.observe" : null);
      const reason = routineFailure === "job.observe" ? "JOB_OBSERVE_FAILED" : routineFailure ? readCode(error) : String(error);
      if (traced) await write(line("error", channel, requestId, { method: read, error: reason }));
      await report(channel, routineFailure ? reason + ": " + routineFailure : reason);
      throw error;
    }
  };
}
