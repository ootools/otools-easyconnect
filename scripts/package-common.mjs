import { createHash } from 'node:crypto';
import { readdirSync, lstatSync } from 'node:fs';
import { resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
export const targets=[{suffix:'macos',os:'darwin',arch:'arm64'}];
export function root(){return resolve(dirname(fileURLToPath(import.meta.url)),'..');}
export function digest(data){return createHash('sha256').update(data).digest('hex');}
export function binaryName(bin,target){return `${bin}-${target.suffix}`;}
export function collectFiles(directory){const out=[];for(const name of readdirSync(directory).sort()){const full=resolve(directory,name);const stat=lstatSync(full);if(stat.isSymbolicLink())throw new Error(`禁止符号链接：${full}`);if(stat.isDirectory())out.push(...collectFiles(full).map(v=>`${name}/${v}`));else if(stat.isFile())out.push(name);}return out;}
export function verifyMachO(data){if(data.length<32||data.readUInt32LE(0)!==0xfeedfacf||data.readUInt32LE(4)!==0x100000c||data.readUInt32LE(12)!==2)throw new Error('原生文件不是 macOS arm64 可执行 Mach-O');}
