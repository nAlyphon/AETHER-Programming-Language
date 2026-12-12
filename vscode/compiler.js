'use strict';
const {execFile} = require('node:child_process');
const {promisify} = require('node:util');
const fs = require('node:fs/promises');
const os = require('node:os');
const path = require('node:path');
const execute = promisify(execFile);

function compilerPath(extensionPath, custom = '', platform = process.platform) {
  if (custom) {
    if (!path.isAbsolute(custom)) throw new Error('aether.compilerPath must be an absolute path.');
    return custom;
  }
  return path.join(extensionPath, 'bin', platform === 'win32' ? 'aether.exe' : 'aether');
}

async function invoke(binary, args, options = {}) {
  try {
    const {stdout, stderr} = await execute(binary, args, {
      windowsHide: true, encoding: 'utf8', timeout: 20_000, maxBuffer: 2 * 1024 * 1024,
      ...options
    });
    return {ok: true, stdout, stderr};
  } catch (error) {
    if (typeof error.code === 'number' && !error.killed) {
      return {ok: false, stdout: error.stdout || '', stderr: error.stderr || ''};
    }
    throw error;
  }
}

async function checkSource(binary, source, signal, sourcePath) {
  const directory = await fs.mkdtemp(path.join(os.tmpdir(), 'aether-vscode-'));
  try {
    const file = path.join(directory, 'buffer.ae');
    await fs.writeFile(file, source, 'utf8');
    const args = ['check', file];
    if (sourcePath) args.push('--source-path', sourcePath);
    return await invoke(binary, args, {signal, timeout: 8_000});
  } finally {
    await fs.rm(directory, {recursive: true, force: true});
  }
}

module.exports = {compilerPath, invoke, checkSource};
