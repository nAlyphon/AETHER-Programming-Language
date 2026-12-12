'use strict';
const vscode = require('vscode');
const {compilerPath, invoke, checkSource} = require('./compiler');
const {parseDiagnostic} = require('./diagnostics');
const path = require('node:path');

const keywords = 'import fn model let var requires ensures return if else while infer using MonteCarlo samples seed true false result'.split(' ');
const types = 'Int Float Real Bool String Unit Array Vector Matrix Distribution Sample'.split(' ');
const builtins = {
  Float: 'Float(Int) → Float — explicit numeric conversion',
  exp: 'exp(Float) → Float', sin: 'sin(Float) → Float', cos: 'cos(Float) → Float',
  abs: 'abs(Float) → Float', log: 'log(Float) → Float — positive argument',
  sqrt: 'sqrt(Float) → Float — nonnegative argument',
  len: 'len(Array<T>) → Int', at: 'at(Array<T>, Int) → T',
  dot: 'dot(Array<Float>, Array<Float>) → Float',
  vec_add: 'vec_add(Vector, Vector) → Vector',
  scale: 'scale(Float, Vector) → Vector',
  norm: 'norm(Vector) → Float — Euclidean norm',
  transpose: 'transpose(Matrix) → Matrix',
  matmul: 'matmul(Matrix, Matrix) → Matrix',
  matvec: 'matvec(Matrix, Vector) → Vector',
  solve: 'solve(Matrix, Vector) → Vector — solve Ax = b',
  sym_simplify: 'sym_simplify(String, String) → String — polynomial simplification',
  sym_diff: 'sym_diff(String, String) → String — polynomial differentiation',
  sym_eval: 'sym_eval(String, String, Float) → Float — polynomial evaluation',
  rk4: 'rk4(f, t0, y0, t1, steps) → Float — scalar initial-value ODE',
  minimize: 'minimize(f, lower, upper, iterations) → Float — bounded unimodal minimization',
  par_map: 'par_map(f, Vector, workers) → Vector — ordered parallel mapping',
  Normal: 'Normal(Float, Float) → Distribution<Float>',
  Uniform: 'Uniform(Float, Float) → Distribution<Float>',
  Bernoulli: 'Bernoulli(Float) → Distribution<Float>',
  Exponential: 'Exponential(Float) → Distribution<Float>',
  expectation: 'expectation(Distribution<Float> | Sample<Float>) → Float',
  variance: 'variance(Distribution<Float> | Sample<Float>) → Float',
  stderr: 'stderr(Sample<Float>) → Float',
  cdf: 'cdf(Distribution<Float>, Float) → Float',
  density: 'density(Distribution<Float>, Float) → Float',
  assert: 'assert(Bool) → Unit', print: 'print(value) → Unit — entry code only',
  grad: 'grad(f, Float) → Float — differentiate a deterministic unary function'
};

function activate(context) {
  const output = vscode.window.createOutputChannel('AETHER');
  const collection = vscode.languages.createDiagnosticCollection('aether');
  const pending = new Map();
  const runs = new Set();
  const status = new Map();
  const selector = [{language: 'aether', scheme: 'file'}, {language: 'aether', scheme: 'untitled'}];
  let disposed = false;
  const isAether = doc => doc?.languageId === 'aether';
  const configuration = doc => vscode.workspace.getConfiguration('aether', doc.uri);
  const binary = doc => compilerPath(context.extensionPath, configuration(doc).get('compilerPath'));
  function cancel(doc) {
    const key = doc.uri.toString();
    const job = pending.get(key);
    if (job) {
      clearTimeout(job.timer);
      job.controller.abort();
      pending.delete(key);
    }
  }
  function schedule(doc, delay = 350, force = false) {
    if (!isAether(doc)) return;
    cancel(doc);
    if (disposed || !vscode.workspace.isTrusted || (!force && !configuration(doc).get('diagnostics'))) {
      collection.delete(doc.uri);
      return;
    }
    const key = doc.uri.toString();
    const job = {controller: new AbortController(), version: doc.version};
    pending.set(key, job);
    job.timer = setTimeout(async () => {
      const source = doc.getText();
      try {
        const result = await checkSource(binary(doc), source, job.controller.signal, doc.uri.scheme === 'file' ? doc.fileName : undefined);
        if (pending.get(key) !== job || doc.version !== job.version || doc.isClosed) return;
        const diagnostic = !result.ok && parseDiagnostic(result.stderr, source);
        if (diagnostic) {
          const range = new vscode.Range(diagnostic.line, diagnostic.start, diagnostic.line, diagnostic.end);
          const problem = new vscode.Diagnostic(range, diagnostic.message, vscode.DiagnosticSeverity.Error);
          problem.source = 'AETHER';
          collection.set(doc.uri, [problem]);
        } else {
          collection.delete(doc.uri);
          if (!result.ok) output.appendLine(result.stderr || 'AETHER check failed without a source diagnostic.');
        }
        status.delete(key);
        if (force) vscode.window.showInformationMessage(result.ok ? 'AETHER: check passed.' : 'AETHER: check failed. See Problems or Output.');
      } catch (error) {
        if (job.controller.signal.aborted || pending.get(key) !== job || disposed) return;
        collection.delete(doc.uri);
        const message = `AETHER compiler unavailable: ${error.message}`;
        if (status.get(key) !== message) {
          status.set(key, message);
          output.appendLine(message);
          if (force) vscode.window.showErrorMessage(message);
        }
      } finally {
        if (pending.get(key) === job) pending.delete(key);
      }
    }, delay);
  }

  async function command(action) {
    const doc = vscode.window.activeTextEditor?.document;
    if (!isAether(doc)) return vscode.window.showWarningMessage('Open an AETHER (.ae) file first.');
    if (!vscode.workspace.isTrusted) return vscode.window.showWarningMessage('Trust this workspace before running the AETHER compiler.');
    if (action === 'check') return schedule(doc, 0, true);
    if (doc.uri.scheme !== 'file' || doc.isDirty) {
      if (!await doc.save() || doc.uri.scheme !== 'file') return;
    }
    const key = doc.uri.toString();
    if (runs.has(key)) return vscode.window.showWarningMessage('An AETHER command is already running for this file.');
    runs.add(key);
    output.show(true);
    output.appendLine(`> aether ${action} ${path.basename(doc.fileName)}`);
    try {
      const result = await invoke(binary(doc), [action, doc.fileName], {cwd: path.dirname(doc.fileName)});
      if (result.stdout) output.appendLine(result.stdout.trimEnd());
      if (result.stderr) output.appendLine(result.stderr.trimEnd());
      output.appendLine(result.ok ? '[finished]' : '[failed]');
    } catch (error) {
      output.appendLine(error.message);
      vscode.window.showErrorMessage(`AETHER: ${error.message}`);
    } finally {
      runs.delete(key);
    }
  }

  async function packageCommand(action) {
    if (!vscode.workspace.isTrusted) return vscode.window.showWarningMessage('Trust this workspace before managing AETHER packages.');
    const folders = vscode.workspace.workspaceFolders || [];
    if (!folders.length) return vscode.window.showWarningMessage('Open an AETHER project folder first.');
    const folder = folders.length === 1 ? folders[0] : await vscode.window.showWorkspaceFolderPick();
    if (!folder || folder.uri.scheme !== 'file') return;
    const packageName = async () => vscode.window.showInputBox({
      prompt: 'Local AETHER package name',
      validateInput: value => /^[A-Za-z0-9_-]{1,64}$/.test(value) ? null : 'Use 1–64 letters, digits, hyphens or underscores.'
    });
    const args = ['pkg', action];
    if (action === 'add' || action === 'remove') {
      const name = await packageName();
      if (!name) return;
      args.push(name);
      if (action === 'add') {
        const selected = await vscode.window.showOpenDialog({canSelectMany: false, canSelectFiles: true, canSelectFolders: false, filters: {AETHER: ['ae']}});
        if (!selected?.length) return;
        args.push(selected[0].fsPath);
      } else {
        const confirmed = await vscode.window.showWarningMessage(`Remove local package "${name}"?`, {modal: true}, 'Remove');
        if (confirmed !== 'Remove') return;
      }
    }
    output.show(true);
    try {
      const configured = vscode.workspace.getConfiguration('aether', folder.uri).get('compilerPath');
      const result = await invoke(compilerPath(context.extensionPath, configured), args, {cwd: folder.uri.fsPath});
      if (result.stdout) output.appendLine(result.stdout.trimEnd());
      if (result.stderr) output.appendLine(result.stderr.trimEnd());
      if (!result.ok) vscode.window.showErrorMessage('AETHER package operation failed. See the AETHER output channel.');
      vscode.workspace.textDocuments.forEach(doc => schedule(doc));
    } catch (error) {
      vscode.window.showErrorMessage(`AETHER package operation failed: ${error.message}`);
    }
  }

  const subscriptions = [
    output, collection,
    vscode.commands.registerCommand('aether.run', () => command('run')),
    vscode.commands.registerCommand('aether.check', () => command('check')),
    vscode.commands.registerCommand('aether.ir', () => command('emit-ir')),
    vscode.commands.registerCommand('aether.pkgInit', () => packageCommand('init')),
    vscode.commands.registerCommand('aether.pkgAdd', () => packageCommand('add')),
    vscode.commands.registerCommand('aether.pkgList', () => packageCommand('list')),
    vscode.commands.registerCommand('aether.pkgRemove', () => packageCommand('remove')),
    vscode.workspace.onDidOpenTextDocument(doc => schedule(doc)),
    vscode.workspace.onDidChangeTextDocument(event => schedule(event.document)),
    vscode.workspace.onDidSaveTextDocument(doc => schedule(doc, 0)),
    vscode.workspace.onDidCloseTextDocument(doc => {
      cancel(doc); collection.delete(doc.uri); status.delete(doc.uri.toString());
    }),
    vscode.workspace.onDidGrantWorkspaceTrust(() => vscode.workspace.textDocuments.forEach(doc => schedule(doc))),
    vscode.workspace.onDidChangeConfiguration(event => {
      if (event.affectsConfiguration('aether')) vscode.workspace.textDocuments.forEach(doc => schedule(doc));
    }),
    vscode.languages.registerCompletionItemProvider(selector, {
      provideCompletionItems() {
        const items = keywords.map(word => new vscode.CompletionItem(word, vscode.CompletionItemKind.Keyword));
        items.push(...types.filter(word => !Object.hasOwn(builtins, word)).map(word => new vscode.CompletionItem(word, vscode.CompletionItemKind.TypeParameter)));
        for (const [word, signature] of Object.entries(builtins)) {
          const item = new vscode.CompletionItem(word, vscode.CompletionItemKind.Function);
          item.detail = signature;
          items.push(item);
        }
        return items;
      }
    }),
    vscode.languages.registerHoverProvider(selector, {
      provideHover(doc, position) {
        const range = doc.getWordRangeAtPosition(position);
        if (!range) return;
        const word = doc.getText(range);
        const signature = Object.hasOwn(builtins, word) ? builtins[word] : undefined;
        if (signature) return new vscode.Hover(signature, range);
      }
    }),
    {dispose() {
      disposed = true;
      for (const job of pending.values()) { clearTimeout(job.timer); job.controller.abort(); }
      pending.clear();
    }}
  ];
  context.subscriptions.push(...subscriptions);
  vscode.workspace.textDocuments.forEach(doc => schedule(doc));
}
module.exports = {activate};
