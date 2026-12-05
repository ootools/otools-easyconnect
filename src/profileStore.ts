import type {PluginDataApi, PluginDataResource} from 'otools-plugin-sdk';
import type {Profile, Settings} from './types';

export const PROFILE_TYPE = 'easyconnect.profile.v1';
export const SETTINGS_TYPE = 'easyconnect.settings.v1';

type DataApi = Pick<PluginDataApi, 'list' | 'get' | 'put' | 'remove'>;
interface ProfilePrivateData {
  version: 1;
  boundRevision: number;
  target: {gateway: string; username: string};
  password: string;
}
type ProfileResource = PluginDataResource<Profile, ProfilePrivateData | null>;
type SettingsResource = PluginDataResource<Settings>;

export interface EasyConnectData {
  profiles: Profile[];
  settings: Settings;
}

const defaultSettings = (): Settings => ({proxyPort: 17890, theme: 'system', language: 'zh-CN'});
const stringList = (value: unknown): string[] => Array.isArray(value) ? value.filter((item): item is string => typeof item === 'string') : [];

function normalizeProfile(value: Partial<Profile>): Profile {
  return {
    id: typeof value.id === 'string' ? value.id : '',
    name: typeof value.name === 'string' ? value.name : '',
    gateway: typeof value.gateway === 'string' ? value.gateway : '',
    username: typeof value.username === 'string' ? value.username : '',
    socksPort: typeof value.socksPort === 'number' ? value.socksPort : null,
    autoReconnect: value.autoReconnect !== false,
    savePassword: value.savePassword === true,
    routes: stringList(value.routes),
    domains: stringList(value.domains),
    dnsServers: stringList(value.dnsServers),
    httpsFingerprint: typeof value.httpsFingerprint === 'string' ? value.httpsFingerprint : null,
    tunnelFingerprint: typeof value.tunnelFingerprint === 'string' ? value.tunnelFingerprint : null,
  };
}

function normalizeSettings(value: Partial<Settings> | undefined): Settings {
  return {
    proxyPort: typeof value?.proxyPort === 'number' ? value.proxyPort : 17890,
    theme: value?.theme === 'light' || value?.theme === 'dark' ? value.theme : 'system',
    language: value?.language === 'en' ? 'en' : 'zh-CN',
  };
}

function sameAccount(left: Profile, right: Profile): boolean {
  return left.id === right.id && left.gateway === right.gateway && left.username === right.username;
}

function checkedPassword(password: string): string {
  if (!password || new TextEncoder().encode(password).length > 16384) throw new Error('密码为空或过长');
  return password;
}

function boundPassword(row: ProfileResource | null, profile: Profile): string | undefined {
  if (!row || row.deleted || !profile.savePassword || !row.data.savePassword || !sameAccount(row.data, profile)) return undefined;
  const privateData = row.privateData;
  if (privateData?.version !== 1 || privateData.boundRevision !== row.revision
      || privateData.target?.gateway !== profile.gateway || privateData.target?.username !== profile.username
      || typeof privateData.password !== 'string' || !privateData.password
      || new TextEncoder().encode(privateData.password).length > 16384) return undefined;
  return privateData.password;
}

export function createEasyConnectStore(api: DataApi | undefined) {
  let profileRevision = 0;
  let settingsRevision = 0;

  async function listProfiles(): Promise<Profile[]> {
    if (!api) return [];
    const profiles: Profile[] = [];
    let cursor: string | undefined;
    do {
      const page = await api.list<Profile>({type: PROFILE_TYPE, limit: 128, cursor});
      for (const row of page.items) {
        profileRevision = Math.max(profileRevision, row.revision);
        if (!row.deleted) profiles.push(normalizeProfile(row.data));
      }
      cursor = page.next ?? undefined;
    } while (cursor !== undefined);
    return profiles;
  }

  async function currentProfile(id: string): Promise<ProfileResource | null> {
    if (!api) return null;
    return api.get<Profile, ProfilePrivateData | null>({type: PROFILE_TYPE, id});
  }

  async function currentSettings(): Promise<SettingsResource | null> {
    if (!api) return null;
    return api.get<Settings>({type: SETTINGS_TYPE, id: 'default'});
  }

  async function writeProfile(profile: Profile, password: string | undefined, current: ProfileResource | null): Promise<Profile> {
    if (!api) throw new Error('统一数据接口不可用');
    const expectedRevision = current?.revision ?? 0;
    const saved = await api.put<Profile, ProfilePrivateData | null>({
      type: PROFILE_TYPE,
      id: profile.id,
      data: normalizeProfile(profile),
      privateData: password === undefined ? null : {
        version: 1,
        boundRevision: expectedRevision + 1,
        target: {gateway: profile.gateway, username: profile.username},
        password,
      },
      expectedRevision,
      recreate: current?.deleted === true,
    });
    profileRevision = Math.max(profileRevision, saved.revision);
    return normalizeProfile(saved.data);
  }

  return {
    async load(): Promise<EasyConnectData> {
      if (!api) return {profiles: [], settings: defaultSettings()};
      const [profiles, settings] = await Promise.all([listProfiles(), currentSettings()]);
      if (settings) settingsRevision = settings.revision;
      return {profiles, settings: normalizeSettings(settings?.deleted ? undefined : settings?.data)};
    },

    async saveProfile(profile: Profile, password?: string): Promise<Profile> {
      if (!api) throw new Error('统一数据接口不可用');
      const current = await currentProfile(profile.id);
      const entered = password ? checkedPassword(password) : undefined;
      const savedPassword = profile.savePassword
        ? entered ?? boundPassword(current, profile)
        : undefined;
      return writeProfile(profile, savedPassword, current);
    },

    async getPassword(profile: Profile): Promise<string | undefined> {
      if (!api) throw new Error('统一数据接口不可用');
      if (!profile.savePassword) return undefined;
      return boundPassword(await currentProfile(profile.id), profile);
    },

    async savePassword(profile: Profile, password: string): Promise<void> {
      if (!api) throw new Error('统一数据接口不可用');
      const current = await currentProfile(profile.id);
      if (!current || current.deleted || !sameAccount(current.data, profile)
          || current.data.savePassword !== profile.savePassword) {
        throw new Error('连接配置已变更，请重新打开连接');
      }
      if (!profile.savePassword) return;
      await writeProfile(normalizeProfile(current.data), checkedPassword(password), current);
    },

    async removeProfile(id: string): Promise<void> {
      if (!api) throw new Error('统一数据接口不可用');
      const current = await currentProfile(id);
      if (!current || current.deleted) return;
      const removed = await api.remove({type: PROFILE_TYPE, id, expectedRevision: current.revision});
      profileRevision = Math.max(profileRevision, removed.revision);
    },

    async saveSettings(settings: Settings): Promise<Settings> {
      if (!api) throw new Error('统一数据接口不可用');
      const current = await currentSettings();
      const saved = await api.put<Settings>({
        type: SETTINGS_TYPE,
        id: 'default',
        data: normalizeSettings(settings),
        expectedRevision: current?.revision ?? 0,
        recreate: current?.deleted === true,
      });
      settingsRevision = saved.revision;
      return normalizeSettings(saved.data);
    },

    revisions: () => ({profile: profileRevision, settings: settingsRevision}),
  };
}
