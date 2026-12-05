import test from 'node:test';
import assert from 'node:assert/strict';
import {createEasyConnectStore, PROFILE_TYPE} from '../src/profileStore.ts';
import {profile, memoryBroker} from './store-fixture.mjs';

const key = `${PROFILE_TYPE}:office`;

test('password persists only in privateData and never appears in loaded configuration', async () => {
  const broker = memoryBroker();
  const store = createEasyConnectStore(broker.api);
  const saved = await store.saveProfile({...profile(), password: 'untrusted', code: '000000'}, 'test-password');
  const row = broker.rows.get(key);
  assert.deepEqual(saved, profile());
  assert.deepEqual(row.data, profile());
  assert.deepEqual(row.privateData, {
    version: 1, boundRevision: row.revision,
    target: {gateway: profile().gateway, username: 'alice'}, password: 'test-password',
  });
  assert.equal(JSON.stringify(await store.load()).includes('test-password'), false);
  assert.equal(await store.getPassword(profile()), 'test-password');
});

test('ordinary profile edits preserve and rebind the saved password', async () => {
  const broker = memoryBroker();
  const store = createEasyConnectStore(broker.api);
  await store.saveProfile(profile(), 'keep-me');
  const changed = profile({name: 'Renamed', routes: ['10.1.0.0/16']});
  await store.saveProfile(changed, '');
  assert.equal(await store.getPassword(changed), 'keep-me');
  assert.equal(broker.rows.get(key).privateData.boundRevision, 2);
});

for (const changed of [profile({gateway: 'https://new.example'}), profile({username: 'bob'})]) {
  test(`changing ${changed.username === 'bob' ? 'username' : 'gateway'} clears the previous password`, async () => {
    const broker = memoryBroker();
    const store = createEasyConnectStore(broker.api);
    await store.saveProfile(profile(), 'old-secret');
    await store.saveProfile(changed);
    assert.equal(broker.rows.get(key).privateData, null);
    assert.equal(await store.getPassword(changed), undefined);
  });
}

test('disabling saving clears privateData and refuses to persist an entered password', async () => {
  const broker = memoryBroker();
  const store = createEasyConnectStore(broker.api);
  await store.saveProfile(profile(), 'old-secret');
  const disabled = profile({savePassword: false});
  await store.saveProfile(disabled, 'must-not-persist');
  await store.savePassword(disabled, 'one-time-only');
  assert.equal(broker.rows.get(key).privateData, null);
  assert.equal(await store.getPassword(disabled), undefined);
  assert.equal(JSON.stringify([...broker.rows.values()]).includes('one-time-only'), false);
});

test('deleting and recreating a profile never revives the deleted password', async () => {
  const broker = memoryBroker();
  const store = createEasyConnectStore(broker.api);
  await store.saveProfile(profile(), 'deleted-password');
  await store.removeProfile('office');
  assert.equal(broker.rows.get(key).privateData, null);
  await store.saveProfile(profile());
  assert.equal(await store.getPassword(profile()), undefined);
});

test('private reads reject a stale binding even when public identity returns to the old value', async () => {
  const broker = memoryBroker();
  const store = createEasyConnectStore(broker.api);
  await store.saveProfile(profile(), 'stale-password');
  broker.rows.get(key).revision += 2;
  assert.equal(await store.getPassword(profile()), undefined);
  await store.saveProfile(profile({name: 'No stale credential revival'}));
  assert.equal(broker.rows.get(key).privateData, null);
});

test('private reads and writes reject a profile from a different account', async () => {
  const broker = memoryBroker();
  const store = createEasyConnectStore(broker.api);
  await store.saveProfile(profile(), 'alice-password');
  assert.equal(await store.getPassword(profile({username: 'bob'})), undefined);
  await assert.rejects(store.savePassword(profile({username: 'bob'}), 'bob-password'), /配置已变更/);
  assert.equal(await store.getPassword(profile()), 'alice-password');
});

test('an entered password updates privateData using the current revision', async () => {
  const broker = memoryBroker();
  const store = createEasyConnectStore(broker.api);
  await store.saveProfile(profile());
  await store.savePassword(profile(), 'entered-password');
  assert.equal(await store.getPassword(profile()), 'entered-password');
  assert.equal(broker.writes.at(-1).expectedRevision, 1);
  assert.deepEqual(broker.rows.get(key).data, profile());
});

test('password CAS conflict surfaces without retrying against a newer identity', async () => {
  const broker = memoryBroker();
  const store = createEasyConnectStore(broker.api);
  await store.saveProfile(profile(), 'original');
  const put = broker.api.put;
  broker.api.put = async request => {
    broker.rows.get(key).revision += 1;
    return put(request);
  };
  await assert.rejects(store.savePassword(profile(), 'replacement'), {code: 'conflict'});
  assert.equal(broker.rows.get(key).privateData.password, 'original');
});

test('loading follows list pages past tombstones without exposing any private fields', async () => {
  const broker = memoryBroker();
  for (let i = 0; i < 128; i++) {
    broker.rows.set(`${PROFILE_TYPE}:deleted-${i}`, {type: PROFILE_TYPE, id: `deleted-${i}`, revision: 1, deleted: true, data: null});
  }
  const store = createEasyConnectStore(broker.api);
  await store.saveProfile(profile(), 'not-in-config');
  const loaded = await store.load();
  assert.deepEqual(loaded.profiles, [profile()]);
  assert.equal(JSON.stringify(loaded).includes('not-in-config'), false);
});
