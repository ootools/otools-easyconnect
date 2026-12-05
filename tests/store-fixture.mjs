import assert from 'node:assert/strict';

export const profile = (overrides = {}) => ({
  id: 'office', name: 'Office', gateway: 'https://vpn.example', username: 'alice',
  socksPort: null, autoReconnect: true, savePassword: true, routes: [], domains: [],
  dnsServers: [], httpsFingerprint: null, tunnelFingerprint: null, ...overrides,
});

export function memoryBroker() {
  const rows = new Map();
  const writes = [];
  const api = {
    async list({type, cursor, limit}) {
      const items = [...rows.values()].filter(row => row.type === type);
      const start = Number(cursor ?? 0);
      const end = start + limit;
      return {items: structuredClone(items.slice(start, end)), next: end < items.length ? String(end) : null, after: 'snapshot'};
    },
    async get({type, id}) { return structuredClone(rows.get(`${type}:${id}`) ?? null); },
    async put(request) {
      const key = `${request.type}:${request.id}`;
      const old = rows.get(key);
      if (request.expectedRevision !== (old?.revision ?? 0)) throw Object.assign(new Error('conflict'), {code: 'conflict'});
      if (old?.deleted) assert.equal(request.recreate, true);
      writes.push(structuredClone(request));
      const row = {
        provider: {source: 'installed', uuid: 'otools-easyconnect'},
        type: request.type, id: request.id, revision: request.expectedRevision + 1,
        updatedAt: 1, deleted: false, data: request.data, privateData: request.privateData ?? null,
      };
      rows.set(key, structuredClone(row));
      return structuredClone(row);
    },
    async remove(request) {
      const key = `${request.type}:${request.id}`;
      const old = rows.get(key);
      assert.equal(request.expectedRevision, old.revision);
      const row = {...old, revision: old.revision + 1, deleted: true, data: null, privateData: null};
      rows.set(key, row);
      return structuredClone(row);
    },
  };
  return {api, rows, writes};
}
