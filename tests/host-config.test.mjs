import test from 'node:test';
import assert from 'node:assert/strict';
import {connectHost} from '../src/host.ts';

function localStorageStub() {
  const values = new Map();
  return {
    getItem: (key) => values.get(key) ?? null,
    setItem: (key, value) => values.set(key, String(value)),
    removeItem: (key) => values.delete(key),
  };
}

test('connectHost applies broker configuration before requesting a snapshot', async () => {
  const requests = [];
  let receive;
  const snapshot = {
    profiles: [],
    settings: {proxyPort: 18000, theme: 'dark', language: 'en'},
    sessions: [],
    selectedId: null,
    proxyAddress: '127.0.0.1:18000',
    tun: {enabled: false, state: 'idle'},
  };
  const sidecar = {
    async onEvent(handler) {
      receive = handler;
      return () => {};
    },
    async spawn() {
      return {handle: 'h1', pid: 42};
    },
    async status() {
      return {state: 'running', pid: 42};
    },
    async writeStdin(handle, line) {
      const request = JSON.parse(line);
      requests.push(request);
      const result = request.method === 'snapshot' ? snapshot : {accepted: true};
      receive({handle, event: 'output', stream: 'stdout', data: `${JSON.stringify({id: request.id, result})}\n`});
    },
  };
  globalThis.localStorage = localStorageStub();
  globalThis.window = {otools: {sidecar}};
  const snapshots = [];
  const client = await connectHost(
    {profiles: [], settings: snapshot.settings},
    (value) => snapshots.push(value),
    () => {},
  );
  assert.deepEqual(requests.map((request) => request.method), ['config.apply', 'snapshot']);
  assert.deepEqual(requests[0].params, {profiles: [], settings: snapshot.settings});
  assert.deepEqual(snapshots, [snapshot]);
  client.close();
});
