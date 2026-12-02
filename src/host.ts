import type {OToolsAPI,SidecarEvent} from 'otools-plugin-sdk';
import {Rpc} from './transport';import {emptySnapshot,type Snapshot} from './types';
declare global{interface Window{otools?:OToolsAPI;__OTOOLS_THEME__?:any}}
export interface Client{request(method:string,params?:any):Promise<any>;close():void}
const KEY='otools.easyconnect.sidecar.v1';
export async function connectHost(onSnapshot:(s:Snapshot)=>void,onError:(s:string)=>void):Promise<Client>{
 const api=window.otools?.sidecar;if(!api)throw new Error('需要 OTools 的 sidecar API。请在 OTools 中打开此插件，或使用 ?demo=1 预览界面。');
 let handle='';const early:SidecarEvent[]=[];let earlyBytes=0;
 const rpc=new Rpc(data=>api.writeStdin(handle,data));rpc.onEvent=v=>{if(v.event==='snapshot')onSnapshot(v.snapshot);};
 const receive=(e:SidecarEvent)=>{if(!handle){if(e.event==='output'&&(earlyBytes+=e.data.length)<1024*1024)early.push(e);return;}if(e.handle!==handle)return;
  if(e.event==='output'&&e.stream==='stdout')rpc.feed(e.data);
  if(e.event==='exit'){localStorage.removeItem(KEY);rpc.close();onError('后台服务已停止，请重新打开插件。');}
  if(e.event==='overflow'){rpc.close('后台事件丢失，正在重新同步');void rpc.request('snapshot').then(onSnapshot).catch(e=>onError(e.message));}
 };
 const off=await api.onEvent(receive);
 try{const saved=localStorage.getItem(KEY);if(saved){try{await api.status(saved);handle=saved;}catch{localStorage.removeItem(KEY);}}
  if(!handle){const spawned=await api.spawn('vpn-service',[],{lifetime:'plugin'});handle=spawned.handle;localStorage.setItem(KEY,handle);}for(const e of early)receive(e);onSnapshot(await rpc.request('snapshot'));
 }catch(error){off();rpc.close();throw error;}
 return{request:(m,p)=>rpc.request(m,p),close:()=>{off();rpc.close('界面已关闭');}};
}
