import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
import { root, targetBySuffix, binaryName } from './package-common.mjs';
const ROOT=root();
const i=process.argv.indexOf('--target');
const suffix=i>=0?process.argv[i+1]:'macos';
const target=targetBySuffix(suffix);
const run=(args)=>{const result=spawnSync('cargo',args,{cwd:ROOT,stdio:'inherit'});if(result.status!==0)process.exit(result.status??1);};
run(['build','--release','-p','otools-vpn-service','-p','otools-vpn-helper','-p','otools-vpn-tun']);
fs.mkdirSync(path.join(ROOT,'bin'),{recursive:true});
for(const name of ['vpn-service','vpn-helper','vpn-tun']){
  const packageName=name==='vpn-service'?'otools-vpn-service':name==='vpn-helper'?'otools-vpn-helper':'otools-vpn-tun';
  const source=path.join(ROOT,'target/release',packageName+target.ext);
  if(!fs.existsSync(source))throw new Error(`缺少原生文件：${source}`);
  const destination=path.join(ROOT,'bin',`${name}-${target.suffix}${target.ext}`);
  fs.copyFileSync(source,destination);
  if(target.os!=='win32')fs.chmodSync(destination,0o755);
}
console.log(`Built native sidecars for ${target.suffix}`);
