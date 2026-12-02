import { createHash } from 'node:crypto';
import { readdirSync, lstatSync } from 'node:fs';
import { resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

export const targets = [
  { suffix: 'macos', os: 'darwin', arch: 'arm64', ext: '' },
  { suffix: 'macos-intel', os: 'darwin', arch: 'x64', ext: '' },
  { suffix: 'windows', os: 'win32', arch: 'x64', ext: '.exe' },
  { suffix: 'windows-arm', os: 'win32', arch: 'arm64', ext: '.exe' },
  { suffix: 'linux', os: 'linux', arch: 'x64', ext: '' },
  { suffix: 'linux-arm', os: 'linux', arch: 'arm64', ext: '' },
];
export function root() { return resolve(dirname(fileURLToPath(import.meta.url)), '..'); }
export function digest(data) { return createHash('sha256').update(data).digest('hex'); }
export function binaryName(bin, target) { return `${bin}-${target.suffix}${target.ext}`; }
export function targetBySuffix(suffix) { const target = targets.find((item) => item.suffix === suffix); if (!target) throw new Error(`未知平台：${suffix}`); return target; }
export function collectFiles(directory) { const out=[]; for (const name of readdirSync(directory).sort()) { const full=resolve(directory,name); const stat=lstatSync(full); if (stat.isSymbolicLink()) throw new Error(`禁止符号链接：${full}`); if (stat.isDirectory()) out.push(...collectFiles(full).map((v)=>`${name}/${v}`)); else if (stat.isFile()) out.push(name); } return out; }
export function verifyExecutable(data, target) {
  if (target.os === 'darwin') {
    if (data.length < 32 || data.readUInt32LE(0) !== 0xfeedfacf || data.readUInt32LE(4) !== (target.arch === 'arm64' ? 0x100000c : 0x1000007) || data.readUInt32LE(12) !== 2) throw new Error(`不是 macOS ${target.arch} 可执行 Mach-O`);
  } else if (target.os === 'win32') {
    if (data.length < 64 || data.subarray(0,2).toString() !== 'MZ') throw new Error(`不是 Windows ${target.arch} PE`);
    const pe=data.readUInt32LE(0x3c); if (pe+24>data.length || data.subarray(pe,pe+4).toString('hex')!=='50450000') throw new Error('Windows PE 头无效');
    if (data.readUInt16LE(pe+4) !== (target.arch === 'arm64' ? 0xaa64 : 0x8664)) throw new Error(`Windows ${target.arch} 架构不匹配`);
  } else if (data.length < 64 || data.subarray(0,4).toString('hex') !== '7f454c46' || data[4] !== 2 || data[5] !== 1 || data.readUInt16LE(18) !== (target.arch === 'arm64' ? 183 : 62)) {
    throw new Error(`不是 Linux ${target.arch} ELF`);
  }
}
