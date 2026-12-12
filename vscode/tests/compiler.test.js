'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const fs = require('node:fs');
const {parseDiagnostic} = require('../diagnostics');
const {compilerPath, invoke, checkSource} = require('../compiler');
const root = path.resolve(__dirname, '..');
const binary = compilerPath(root);

test('maps CLI positions to editor positions, including Unicode', () => {
  assert.deepEqual(parseDiagnostic('2:4: bad\n  x\n  ^', 'first\r\na😀b!'), {
    line: 1, start: 4, end: 5, message: 'bad'
  });
  assert.deepEqual(parseDiagnostic('1:4: expected', 'abc'), {line: 0, start: 3, end: 3, message: 'expected'});
  assert.equal(parseDiagnostic('IO error', ''), null);
  const external = parseDiagnostic('C:\\project\\lib.ae:2:3: bad type', 'import "lib.ae";\nprint(1);');
  assert.equal(external.line, 0);
  assert.match(external.message, /Imported module/);
});
test('requires absolute custom compiler paths', () => {
  assert.throws(() => compilerPath(root, 'relative'), /absolute/);
});
test('bundled compiler checks unsaved AETHER and runs a real example', async () => {
  assert.ok(fs.existsSync(binary), 'Stage the native AETHER compiler in vscode/bin before tests');
  assert.equal((await invoke(binary, ['--version'])).stdout.trim(), 'aether 0.2.0');
  const valid = await checkSource(binary, 'let x: Int = 2; print(x);');
  assert.equal(valid.ok, true);
  const source = 'let x: Int = 2.0;';
  const invalid = await checkSource(binary, source);
  assert.equal(invalid.ok, false);
  assert.ok(parseDiagnostic(invalid.stderr, source)?.message);
  const run = await invoke(binary, ['run', path.resolve(root, '..', 'examples', 'factorial.ae')]);
  assert.equal(run.ok, true);
  assert.equal(run.stdout.trim(), '3628800');
  const modules = await checkSource(binary, 'import "math_helpers.ae";\nprint(cube(2.0));', undefined, path.resolve(root, '..', 'examples', 'math_suite.ae'));
  assert.equal(modules.ok, true, modules.stderr);
});
test('declarative files are valid JSON', () => {
  for (const file of ['package.json', 'language-configuration.json', 'syntaxes/aether.tmLanguage.json', 'snippets/aether.json']) {
    assert.ok(JSON.parse(fs.readFileSync(path.join(root, file), 'utf8')));
  }
});

test('Marketplace icon is a square PNG between 128 and 1024 pixels', () => {
  const manifest = JSON.parse(fs.readFileSync(path.join(root, 'package.json'), 'utf8'));
  const icon = fs.readFileSync(path.join(root, manifest.icon));
  assert.equal(icon.subarray(0, 8).toString('hex'), '89504e470d0a1a0a');
  const width = icon.readUInt32BE(16);
  const height = icon.readUInt32BE(20);
  assert.equal(width, height);
  assert.ok(width >= 128 && width <= 1024, `Invalid Marketplace icon: ${width}x${height}`);
});
