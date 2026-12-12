'use strict';
const assert = require('node:assert/strict');
const vscode = require('vscode');

async function waitFor(predicate) {
  for (let i = 0; i < 100; i++) {
    if (predicate()) return;
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  throw new Error('Timed out waiting for AETHER diagnostics');
}

async function run() {
  const folder = vscode.workspace.workspaceFolders[0].uri;
  const uri = vscode.Uri.joinPath(folder, 'editor-smoke.ae');
  const document = await vscode.workspace.openTextDocument(uri);
  assert.equal(document.languageId, 'aether');
  const editor = await vscode.window.showTextDocument(document);
  await vscode.extensions.getExtension('nalyphon.nalyphon-aether-math').activate();
  await waitFor(() => vscode.languages.getDiagnostics(uri).some(problem =>
    problem.source === 'AETHER' && problem.severity === vscode.DiagnosticSeverity.Error));
  const edit = await editor.edit(builder => builder.replace(
    new vscode.Range(0, 0, document.lineCount, 0), 'let n: Int = 2;\nprint(n);\n'));
  assert.equal(edit, true);
  await waitFor(() => vscode.languages.getDiagnostics(uri).length === 0);
  const completions = await vscode.commands.executeCommand('vscode.executeCompletionItemProvider', uri, new vscode.Position(1, 0));
  assert.ok(completions.items.some(item => item.label === 'Normal'));
  const hovers = await vscode.commands.executeCommand('vscode.executeHoverProvider', uri, new vscode.Position(1, 2));
  assert.ok(hovers.length > 0);
  assert.ok(await document.save());
  await vscode.commands.executeCommand('aether.run');
  console.log('AETHER editor smoke test passed');
}
module.exports = {run};
