import test from 'node:test';
import assert from 'node:assert/strict';
import {createProfileClient, PasswordRequiredError} from '../src/profileClient.ts';
import {createEasyConnectStore, PROFILE_TYPE, SETTINGS_TYPE} from '../src/profileStore.ts';
import {profile, memoryBroker} from './store-fixture.mjs';

function fixture(p = profile()) {
  const broker = memoryBroker();
  const store = createEasyConnectStore(broker.api);
  const calls = [];
  let closed = false;
  const runtime = {
    async request(method, params) {
      calls.push({method, params});
      if (method === 'snapshot') return {profiles: [p]};
      return {accepted: true};
    },
    close() { closed = true; },
  };
  return {broker, store, calls, client: createProfileClient(runtime, store), isClosed: () => closed};
}

test('profile saves put password in broker privateData while the configuration RPC omits it', async () => {
  const f = fixture();
  await f.client.request('profiles.save', {profile: profile(), password: 'private-password'});
  assert.equal(f.broker.rows.get(`${PROFILE_TYPE}:office`).privateData.password, 'private-password');
  assert.deepEqual(f.calls, [{method: 'profiles.save', params: {profile: profile()}}]);
});

test('saved password is read for the runtime profile and sent only in connect RPC', async () => {
  const f = fixture();
  await f.store.saveProfile(profile(), 'saved-password');
  await f.client.request('connect', {profileId: 'office'});
  assert.deepEqual(f.calls, [
    {method: 'snapshot', params: undefined},
    {method: 'connect', params: {profileId: 'office', password: 'saved-password'}},
  ]);
});

test('entered password is saved before connecting when persistence is enabled', async () => {
  const f = fixture();
  await f.store.saveProfile(profile());
  await f.client.request('connect', {profileId: 'office', password: 'entered-password'});
  assert.equal(f.broker.rows.get(`${PROFILE_TYPE}:office`).privateData.password, 'entered-password');
  assert.equal(f.calls.at(-1).params.password, 'entered-password');
});

test('one-time passwords reach connect without being persisted', async () => {
  const p = profile({savePassword: false});
  const f = fixture(p);
  await f.store.saveProfile(p);
  await f.client.request('connect', {profileId: 'office', password: 'one-time-password'});
  assert.equal(f.broker.rows.get(`${PROFILE_TYPE}:office`).privateData, null);
  assert.equal(f.calls.at(-1).params.password, 'one-time-password');
});

test('missing saved password requests user input and never calls native connect', async () => {
  const f = fixture();
  await f.store.saveProfile(profile());
  await assert.rejects(f.client.request('connect', {profileId: 'office'}), PasswordRequiredError);
  assert.deepEqual(f.calls.map(call => call.method), ['snapshot']);
});

test('broker failure prevents runtime profile mutation', async () => {
  const f = fixture();
  f.broker.api.put = async () => { throw new Error('storage unavailable'); };
  await assert.rejects(f.client.request('profiles.save', {profile: profile(), password: 'do-not-send'}), /storage unavailable/);
  assert.deepEqual(f.calls, []);
});

test('changed runtime account cannot receive another account saved password', async () => {
  const f = fixture(profile({gateway: 'https://other.example'}));
  await f.store.saveProfile(profile(), 'original-password');
  await assert.rejects(f.client.request('connect', {profileId: 'office'}), PasswordRequiredError);
  assert.equal(f.calls.some(call => call.method === 'connect'), false);
  await assert.rejects(f.client.request('connect', {profileId: 'office', password: 'replacement'}), /配置已变更/);
  assert.equal(f.calls.some(call => call.method === 'connect'), false);
});

test('settings, deletion and close preserve their broker/runtime responsibilities', async () => {
  const f = fixture();
  await f.store.saveProfile(profile(), 'delete-me');
  const settings = {proxyPort: 18100, theme: 'dark', language: 'en'};
  await f.client.request('settings.save', {settings});
  assert.deepEqual(f.broker.rows.get(`${SETTINGS_TYPE}:default`).data, settings);
  await f.client.request('profiles.delete', {profileId: 'office'});
  assert.equal(f.broker.rows.get(`${PROFILE_TYPE}:office`).deleted, true);
  assert.equal(f.broker.rows.get(`${PROFILE_TYPE}:office`).privateData, null);
  assert.deepEqual(f.calls.map(call => call.method), ['settings.save', 'profiles.delete']);
  f.client.close();
  assert.equal(f.isClosed(), true);
});
