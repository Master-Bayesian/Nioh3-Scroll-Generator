import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  formatVersionLabel,
  isBetaVersion,
  shouldShowStartupBetaNotice,
} from '../../workshop/BetaStartupNotice';

test('isBetaVersion matches beta prereleases only', () => {
  assert.equal(isBetaVersion('0.8.18-beta'), true);
  assert.equal(isBetaVersion('0.8.18-beta.5'), true);
  assert.equal(isBetaVersion('0.8.18-beta.6'), true);
  assert.equal(isBetaVersion('v0.8.18-BETA.12'), true);
  assert.equal(isBetaVersion(' 0.8.18-beta.6 '), true);

  assert.equal(isBetaVersion(''), false);
  assert.equal(isBetaVersion('0.8.18'), false);
  assert.equal(isBetaVersion('0.8.19'), false);
  assert.equal(isBetaVersion('0.9.0'), false);
  assert.equal(isBetaVersion('0.8.18-rc.1'), false);
  assert.equal(isBetaVersion('0.8.8-arc-preview'), false);
  assert.equal(isBetaVersion('0.8.3-test'), false);
  assert.equal(isBetaVersion('0.8.11-ui-e2e'), false);
  assert.equal(isBetaVersion('0.8.18-beta.5+build.1'), false);
});

test('shouldShowStartupBetaNotice matches beta prereleases and 0.8.18/0.8.19 early stable releases', () => {
  assert.equal(shouldShowStartupBetaNotice('0.8.18'), true);
  assert.equal(shouldShowStartupBetaNotice('v0.8.18'), true);
  assert.equal(shouldShowStartupBetaNotice('V0.8.18'), true);
  assert.equal(shouldShowStartupBetaNotice(' 0.8.18 '), true);
  assert.equal(shouldShowStartupBetaNotice('0.8.19'), true);
  assert.equal(shouldShowStartupBetaNotice('v0.8.19'), true);
  assert.equal(shouldShowStartupBetaNotice(' 0.8.19 '), true);
  assert.equal(shouldShowStartupBetaNotice('0.8.18-beta'), true);
  assert.equal(shouldShowStartupBetaNotice('0.8.18-beta.5'), true);
  assert.equal(shouldShowStartupBetaNotice('0.8.18-beta.6'), true);
  assert.equal(shouldShowStartupBetaNotice('v0.8.18-BETA.12'), true);

  assert.equal(shouldShowStartupBetaNotice(''), false);
  assert.equal(shouldShowStartupBetaNotice('   '), false);
  assert.equal(shouldShowStartupBetaNotice('0.8.20'), false);
  assert.equal(shouldShowStartupBetaNotice('v0.8.20'), false);
  assert.equal(shouldShowStartupBetaNotice('0.9.0'), false);
  assert.equal(shouldShowStartupBetaNotice('vv0.8.18'), false);
  assert.equal(shouldShowStartupBetaNotice('0.8.18-rc.1'), false);
  assert.equal(shouldShowStartupBetaNotice('0.8.18-beta.5+build.1'), false);
});

test('formatVersionLabel prefixes v exactly once', () => {
  assert.equal(formatVersionLabel('0.8.18-beta.5'), 'v0.8.18-beta.5');
  assert.equal(formatVersionLabel('v0.8.18-beta.6'), 'v0.8.18-beta.6');
  assert.equal(formatVersionLabel('V0.8.18-beta.6'), 'V0.8.18-beta.6');
  assert.equal(formatVersionLabel(' 0.8.18-beta.5 '), 'v0.8.18-beta.5');
  assert.equal(formatVersionLabel('0.8.18'), 'v0.8.18');
});
