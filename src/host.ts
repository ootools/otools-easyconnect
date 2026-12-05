import type {OToolsAPI, SidecarEvent} from 'otools-plugin-sdk';
import {Rpc} from './transport.ts';
import type {EasyConnectData} from './profileStore.ts';
import {type Snapshot} from './types.ts';

declare global {
  interface Window {
    otools?: OToolsAPI;
    __OTOOLS_THEME__?: any;
  }
}

export interface Client {
  request(method: string, params?: any): Promise<any>;
  close(): void;
}

const KEY = 'otools.easyconnect.sidecar.v1';

export async function connectHost(
  config: EasyConnectData,
  onSnapshot: (snapshot: Snapshot) => void,
  onError: (message: string) => void,
): Promise<Client> {
  const api = window.otools?.sidecar;
  if (!api) throw new Error('需要 OTools 的 sidecar API。请在 OTools 中打开此插件，或使用 ?demo=1 预览界面。');

  let handle = '';
  const early: SidecarEvent[] = [];
  let earlyBytes = 0;
  let configured = false;
  const rpc = new Rpc((data) => api.writeStdin(handle, data));
  rpc.onEvent = (value) => {
    if (configured && value.event === 'snapshot') onSnapshot(value.snapshot);
  };
  const receive = (event: SidecarEvent) => {
    if (!handle) {
      if (event.event === 'output' && (earlyBytes += event.data.length) < 1024 * 1024) early.push(event);
      return;
    }
    if (event.handle !== handle) return;
    if (event.event === 'output' && event.stream === 'stdout') rpc.feed(event.data);
    if (event.event === 'exit') {
      localStorage.removeItem(KEY);
      rpc.close();
      onError('后台服务已停止，请重新打开插件。');
    }
    if (event.event === 'overflow') {
      rpc.close('后台事件丢失，正在重新同步');
      void rpc.request('snapshot').then(onSnapshot).catch((error) => onError(error.message));
    }
  };
  const off = await api.onEvent(receive);

  try {
    const saved = localStorage.getItem(KEY);
    if (saved) {
      try {
        await api.status(saved);
        handle = saved;
      } catch {
        localStorage.removeItem(KEY);
      }
    }
    if (!handle) {
      const spawned = await api.spawn('vpn-service', [], {lifetime: 'plugin'});
      handle = spawned.handle;
      localStorage.setItem(KEY, handle);
    }
    for (const event of early) receive(event);
    await rpc.request('config.apply', {profiles: config.profiles, settings: config.settings});
    configured = true;
    onSnapshot(await rpc.request('snapshot'));
  } catch (error) {
    off();
    rpc.close();
    throw error;
  }

  return {
    request: (method, params) => rpc.request(method, params),
    close: () => {
      off();
      rpc.close('界面已关闭');
    },
  };
}
