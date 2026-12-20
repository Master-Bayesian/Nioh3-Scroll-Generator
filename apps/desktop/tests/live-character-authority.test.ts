import { test } from 'node:test';
import assert from 'node:assert/strict';
import { LiveCharacterAuthority } from '../../workshop/live-character-authority';

test('compatibility acceptance invalidates clean snapshots and queued writes', () => {
  const authority = new LiveCharacterAuthority();
  const queued = authority.revision;
  authority.invalidate(false);
  assert.equal(authority.permits(queued), false);
  assert.equal(authority.reviewRequired, false);
  assert.equal(authority.permits(authority.revision), true);
});

test('dirty draft review blocks fresh authority until explicit discard', () => {
  const authority = new LiveCharacterAuthority();
  const queued = authority.revision;
  authority.invalidate(true);
  const reviewing = authority.revision;
  assert.equal(authority.reviewRequired, true);
  assert.equal(authority.permits(queued), false);
  assert.equal(authority.permits(reviewing), false);

  authority.discardDraft();
  assert.equal(authority.reviewRequired, false);
  assert.equal(authority.permits(reviewing), false);
  assert.equal(authority.permits(queued), false);
  assert.equal(authority.permits(authority.revision), true);
});
