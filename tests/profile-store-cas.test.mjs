import test from 'node:test';
import assert from 'node:assert/strict';
import {createEasyConnectStore, PROFILE_TYPE, SETTINGS_TYPE} from '../src/profileStore.ts';

const profile = (overrides = {}) => ({
  id: 'office',
  name: 'Office',
  gateway: 'https://vpn.example',
  username: 'alice',
  socksPort: null,
  autoReconnect: true,
  savePassword: true,
  routes: [],
  domains: [],
  dnsServers: [],
  httpsFingerprint: null,
  tunnelFingerprint: null,
  ...overrides,
});

function api() {
  const rows = new Map();
  const calls = [];
  const data = {
    list: async ({type}) => ({items: [...rows.values()].filter((row) => row.type === type), next: null, after: 'a'}),
    get: async ({type, id}) => rows.get(`${type}:${id}`) ?? null,
    put: async (request) => {
      calls.push({kind: 'put', request});
      const key = `${request.type}:${request.id}`;
      const old = rows.get(key);
      assert.equal(request.expectedRevision, old?.revision ?? 0);
      if (old?.deleted) assert.equal(request.recreate, true);
      const row = {
        provider: {source: 'installed', uuid: 'otools-easyconnect'},
        type: request.type,
        id: request.id,
        revision: (old?.revision ?? 0) + 1,
        updatedAt: 1,
        deleted: false,
        data: request.data,
      };
      rows.set(key, row);
      return row;
    },
    remove: async (request) => {
      calls.push({kind: 'remove', request});
      const key = `${request.type}:${request.id}`;
      const old = rows.get(key);
      assert.equal(request.expectedRevision, old?.revision);
      const row = {...old, revision: old.revision + 1, deleted: true, data: null};
      rows.set(key, row);
      return row;
    },
  };
  return {data, rows, calls};
}

test('saveProfile reads the current revision and keeps only the persistence flag', async () => {
  const memory = api();
  memory.rows.set(`${PROFILE_TYPE}:office`, {
    type: PROFILE_TYPE,
    id: 'office',
    revision: 7,
    deleted: false,
    data: profile({savePassword: false}),
  });
  const store = createEasyConnectStore(memory.data);
  const saved = await store.saveProfile({...profile(), password: 'MUST_NOT_PERSIST', code: '000000'});
  assert.equal(saved.savePassword, true);
  assert.equal(memory.calls[0].request.expectedRevision, 7);
  assert.deepEqual(memory.rows.get(`${PROFILE_TYPE}:office`).data, profile());
  assert.equal('password' in memory.rows.get(`${PROFILE_TYPE}:office`).data, false);
  assert.equal('code' in memory.rows.get(`${PROFILE_TYPE}:office`).data, false);
});

test('removeProfile reads the current revision before issuing a tombstone', async () => {
  const memory = api();
  memory.rows.set(`${PROFILE_TYPE}:office`, {
    type: PROFILE_TYPE,
    id: 'office',
    revision: 9,
    deleted: false,
    data: profile(),
  });
  const store = createEasyConnectStore(memory.data);
  await store.removeProfile('office');
  assert.deepEqual(memory.calls[0], {
    kind: 'remove',
    request: {type: PROFILE_TYPE, id: 'office', expectedRevision: 9},
  });
});

test('saveSettings reads the current revision before writing the local record', async () => {
  const memory = api();
  memory.rows.set(`${SETTINGS_TYPE}:default`, {
    type: SETTINGS_TYPE,
    id: 'default',
    revision: 4,
    deleted: false,
    data: {proxyPort: 18000, theme: 'dark', language: 'en'},
  });
  const store = createEasyConnectStore(memory.data);
  await store.saveSettings({proxyPort: 18001, theme: 'light', language: 'zh-CN'});
  assert.equal(memory.calls[0].request.expectedRevision, 4);
});
