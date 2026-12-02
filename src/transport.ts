import type {Challenge,Profile} from './types.ts';
export class Rpc {
 private buffer='';private sequence=0;
 private pending=new Map<number,{resolve:(v:any)=>void;reject:(e:Error)=>void;timer:ReturnType<typeof setTimeout>}>();
 onEvent:(value:any)=>void=()=>{};
 private write:(text:string)=>void|Promise<void>;
 constructor(write:(text:string)=>void|Promise<void>){this.write=write;}
 request(method:string,params:unknown={}):Promise<any>{const id=++this.sequence;return new Promise((resolve,reject)=>{const timer=setTimeout(()=>{this.pending.delete(id);reject(new Error('后台响应超时，请检查系统授权或连接状态'));},150000);this.pending.set(id,{resolve,reject,timer});try{Promise.resolve(this.write(JSON.stringify({id,method,params})+'\n')).catch(error=>{clearTimeout(timer);this.pending.delete(id);reject(error);});}catch(error){clearTimeout(timer);this.pending.delete(id);reject(error);}});}
 feed(chunk:string){this.buffer+=chunk;if(this.buffer.length>1024*1024){this.close('后台输出过大，需要重新同步');return;}let n:number;while((n=this.buffer.indexOf('\n'))>=0){const line=this.buffer.slice(0,n);this.buffer=this.buffer.slice(n+1);if(!line.trim())continue;let v:any;try{v=JSON.parse(line);}catch{continue;}if(v.id!=null){const p=this.pending.get(v.id);if(p){clearTimeout(p.timer);this.pending.delete(v.id);v.error?p.reject(new Error(v.error.message||'操作失败')):p.resolve(v.result);}}else if(v.event)this.onEvent(v);}}
 close(message='后台服务已停止'){this.buffer='';for(const p of this.pending.values()){clearTimeout(p.timer);p.reject(new Error(message));}this.pending.clear();}
}
export function challengeParams(current:Pick<Challenge,'profileId'|'attemptId'|'challengeId'>|undefined,expected:Pick<Challenge,'profileId'|'attemptId'|'challengeId'>,code?:string){if(!current||['profileId','attemptId','challengeId'].some(k=>(current as any)[k]!== (expected as any)[k]))throw new Error('验证码窗口已过期，请重新打开');return{profileId:current.profileId,attemptId:current.attemptId,challengeId:current.challengeId,...(code===undefined?{}:{code})};}
export function exportProfiles(profiles:Partial<Profile>[]){return profiles.map(p=>({id:p.id,name:p.name,gateway:p.gateway,username:p.username,socksPort:p.socksPort??null,autoReconnect:p.autoReconnect??true,savePassword:false,routes:p.routes??[],domains:p.domains??[],dnsServers:p.dnsServers??[],httpsFingerprint:p.httpsFingerprint??null,tunnelFingerprint:p.tunnelFingerprint??null}));}
