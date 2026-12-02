import fs from 'node:fs';import {pathToFileURL} from 'node:url';
const token=v=>{const t=String(v||'').replace(/^Bearer\s+/i,'');if(!/^xy_pat_[0-9a-fA-F]{64}$/.test(t))throw new Error('XYCLOUD_PAT 格式无效');return t};
const https=u=>{const x=new URL(u);if(x.protocol!=='https:'||x.username||x.password)throw new Error('市场地址必须使用 HTTPS');return x};
export function payload(manifest,repo,tag,version,meta){
  const base=`https://github.com/${repo}/releases/download/${encodeURIComponent(tag)}`;
  const platforms=meta.platforms||[];
  const out={...manifest,version,logo:`https://raw.githubusercontent.com/${repo}/${encodeURIComponent(tag)}/logo.svg`,supportMacos:platforms.some((suffix)=>suffix.startsWith('macos')),supportWindows:platforms.some((suffix)=>suffix.startsWith('windows')),supportLinux:platforms.some((suffix)=>suffix.startsWith('linux')),packageMode:1,packageUrl:''};
  for(const suffix of ['macos','macos-intel','windows','windows-arm','linux','linux-arm']){
    const field={macos:'packageUrlMacos','macos-intel':'packageUrlMacosIntel',windows:'packageUrlWindows','windows-arm':'packageUrlWindowsArm',linux:'packageUrlLinux','linux-arm':'packageUrlLinuxArm'}[suffix];
    out[field]=platforms.includes(suffix)?`${base}/otools-easyconnect-${version}-${suffix}.oplg`:'';
  }
  delete out.devUrl;delete out.quickDev;
  const min=out.minOToolsVersion||out.minOtoolsVersion;delete out.minOtoolsVersion;if(min)out.minOToolsVersion=min;
  out.sidecars=manifest.sidecars;
  return out;
}
async function main(){const env=process.env;const manifest=JSON.parse(fs.readFileSync(env.PLUGIN_MANIFEST||'plugin.json','utf8'));const meta=JSON.parse(fs.readFileSync(env.PACK_META||'dist-pack/meta.json','utf8'));const access=token(env.XYCLOUD_PAT);const url=https(env.OTOOLS_MARKET_API||'https://otools-api.lingyun.net/api/v1/otools/plugin/publish');const res=await fetch(url,{method:'POST',redirect:'error',signal:AbortSignal.timeout(30000),headers:{Authorization:`Bearer ${access}`,'Content-Type':'application/json'},body:JSON.stringify(payload(manifest,env.GITHUB_REPOSITORY,env.RELEASE_TAG,env.RELEASE_VERSION||manifest.version,meta))});if(!res.ok)throw new Error(`市场请求失败 HTTP ${res.status}`);const data=await res.json();if(Number(data.code)!==200)throw new Error(`市场拒绝，业务码 ${data.code}`);console.log('插件市场发布成功');}
if(import.meta.url===pathToFileURL(process.argv[1]).href)main().catch(e=>{console.error(e.message);process.exit(1)});
