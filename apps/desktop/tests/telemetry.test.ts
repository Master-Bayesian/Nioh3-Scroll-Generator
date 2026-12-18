import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import {
  loadTelemetryStatus,
  resolveTelemetryGameVersion,
  sendStartupTelemetry,
  updateTelemetryEnabled,
} from '../../workshop/telemetry';
import type { GameInstallationInspection, TelemetryApi, TelemetryStatus } from '../src/review-api';

function inspection(fileVersion: string | null, displayVersion: string | null): GameInstallationInspection {
  return {
    executable: fileVersion ? 'D:/fixture/Nioh3.exe' : null,
    file_version: fileVersion,
    restart_required: false,
    source: 'automatic',
    identity_error: null,
    compatibility: {
      status: fileVersion ? 'known' : 'unavailable',
      display_version: displayVersion,
      data_version: displayVersion,
      resource_directory: null,
      runtime_profile: null,
      features: {
        offline_scroll_generation: 'supported',
        character_read_edit: 'supported',
        native_scroll_add: 'supported',
        native_equipment_add: 'supported',
      },
      reason: 'fixture',
    },
  };
}

test('resolveTelemetryGameVersion prefers file version, then display version, then unknown', () => {
  assert.equal(resolveTelemetryGameVersion(inspection('3.0.1.0', 'PC v3.01')), '3.0.1.0');
  assert.equal(resolveTelemetryGameVersion(inspection(null, 'PC v3.01')), 'PC v3.01');
  assert.equal(resolveTelemetryGameVersion(inspection('   ', '  ')), 'unknown');
  assert.equal(resolveTelemetryGameVersion(null), 'unknown');
});

test('telemetry helpers safely no-op when bridge is absent', async () => {
  assert.equal(await loadTelemetryStatus(undefined), null);
  assert.equal(await updateTelemetryEnabled(undefined, false), null);
  assert.equal(
    await sendStartupTelemetry(undefined, { channel: 'stable', locale: 'zh-CN', game_version: 'unknown' }),
    false,
  );
});

test('telemetry helpers forward status, toggle, and ping calls and swallow errors', async () => {
  const initial: TelemetryStatus = {
    enabled: true,
    disabledByEnv: false,
    lastSentDay: null,
    lastSentVersion: null,
  };
  const calls: Array<{ method: string; arg: unknown }> = [];
  const api: TelemetryApi = {
    async status() {
      calls.push({ method: 'status', arg: null });
      return initial;
    },
    async setEnabled(enabled) {
      calls.push({ method: 'setEnabled', arg: enabled });
      return { ...initial, enabled };
    },
    async ping(payload) {
      calls.push({ method: 'ping', arg: payload });
      return { queued: true };
    },
  };

  assert.deepEqual(await loadTelemetryStatus(api), initial);
  assert.equal((await updateTelemetryEnabled(api, false))?.enabled, false);
  assert.equal(
    await sendStartupTelemetry(api, { channel: 'beta', locale: 'en-US', game_version: '3.0.1.0' }),
    true,
  );
  assert.deepEqual(calls, [
    { method: 'status', arg: null },
    { method: 'setEnabled', arg: false },
    { method: 'ping', arg: { channel: 'beta', locale: 'en-US', game_version: '3.0.1.0' } },
  ]);

  const failing: TelemetryApi = {
    async status() { throw new Error('offline'); },
    async setEnabled() { throw new Error('disk'); },
    async ping() { throw new Error('network'); },
  };
  assert.equal(await loadTelemetryStatus(failing), null);
  assert.equal(await updateTelemetryEnabled(failing, true), null);
  assert.equal(
    await sendStartupTelemetry(failing, { channel: 'stable', locale: 'ja-JP', game_version: 'unknown' }),
    false,
  );
});

test('telemetry settings and privacy copy are localized in zh-CN, en-US, and ja-JP', async () => {
  const locales = JSON.parse(await readFile('apps/workshop/ui-locales.json', 'utf8')) as {
    ui: Record<string, string[]>;
  };
  const required = [
    '匿名使用统计',
    '已通过环境变量禁用匿名使用统计。',
    '默认开启，每天仅发送一次随机匿名哈希、软件版本、更新通道、界面语言和已检测的游戏版本，绝不收集 Steam ID、IP 或存档文件，可随时关闭。',
    '联网仅用于检查和下载更新（连接 GitHub），以及默认开启的每日匿名活跃统计（仅发送随机匿名哈希、软件版本、更新通道、界面语言和游戏版本，可在设置中随时关闭），不会上传 Steam ID、IP、存档或个人信息。“反馈问题”生成的文件保存在你自己的电脑上，由你决定是否发送。',
  ];
  for (const key of required) {
    const entry = locales.ui[key];
    assert.ok(Array.isArray(entry) && entry.length === 2, `Missing locale entry: ${key}`);
    assert.ok(entry[0].trim().length > 0, `Empty en-US entry: ${key}`);
    assert.ok(entry[1].trim().length > 0, `Empty ja-JP entry: ${key}`);
  }
});
