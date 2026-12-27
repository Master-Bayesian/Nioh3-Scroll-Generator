import {test} from 'node:test';
import assert from 'node:assert/strict';
import {backupOwner, invalidateSessionReads, sessionOwner} from '../src/session-reads';
import type {SaveSessionState} from '../src/save-session';

test('a registered save owns its history independently of a readable inventory', () => {
  const selected = {save_id:'s',save_slot:1,account_id:'a',path:'fixture'};
  const state:SaveSessionState = {selected,inventory:null,selectionEpoch:3,plan:null,
    planExpiresAt:null,receipt:null,uncertainOperationId:null,busy:false,error:'read failed'};
  const owner = backupOwner(state,1);
  assert.ok(owner);
  assert.equal(sessionOwner(state,1),'');
  assert.equal(backupOwner({...state,selected:null},1),'');
  for (const next of [
    {...state,selectionEpoch:4},
    {...state,selected:{...selected,account_id:'b'}},
    {...state,selected:{...selected,save_slot:2}},
    {...state,uncertainOperationId:'pending'},
  ]) assert.notEqual(backupOwner(next,1),owner);
  assert.notEqual(backupOwner(state,2),owner);
  invalidateSessionReads();
  assert.notEqual(backupOwner(state,1),owner);
});
