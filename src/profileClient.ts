import type {Client} from './host.ts';
import type {createEasyConnectStore} from './profileStore.ts';
import type {Snapshot} from './types.ts';

type Store = ReturnType<typeof createEasyConnectStore>;

export class PasswordRequiredError extends Error {
  constructor() {
    super('请输入本次连接密码');
    this.name = 'PasswordRequiredError';
  }
}

/** Broker owns persisted configuration/credentials; the sidecar owns running sessions. */
export function createProfileClient(runtime: Client, store: Store): Client {
  return {
    async request(method, params = {}) {
      switch (method) {
        case 'profiles.save': {
          const profile = await store.saveProfile(params.profile, params.password);
          return runtime.request(method, {profile});
        }
        case 'profiles.delete':
          await store.removeProfile(params.profileId);
          return runtime.request(method, {profileId: params.profileId});
        case 'settings.save': {
          const settings = await store.saveSettings(params.settings);
          return runtime.request(method, {settings});
        }
        case 'connect': {
          const snapshot: Snapshot = await runtime.request('snapshot');
          const profile = snapshot.profiles.find(item => item.id === params.profileId);
          if (!profile) throw new Error('连接不存在');
          let password: string | undefined;
          const entered = params.password;
          if (typeof entered === 'string' && entered) {
            await store.savePassword(profile, entered);
            password = entered;
          } else {
            password = await store.getPassword(profile);
          }
          if (!password) throw new PasswordRequiredError();
          return runtime.request(method, {profileId: profile.id, password});
        }
        default:
          return runtime.request(method, params);
      }
    },
    close: () => runtime.close(),
  };
}
