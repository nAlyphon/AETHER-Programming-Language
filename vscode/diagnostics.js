'use strict';

// The CLI reports a one-based Unicode scalar column; the editor uses UTF-16.
function parseDiagnostic(stderr, source) {
  const firstLine = stderr.split(/\r?\n/, 1)[0];
  const match = /^(\d+):(\d+): (.+)$/.exec(firstLine);
  const lines = source.split(/\r?\n/);
  if (!match) {
    const imported = /^(.+):(\d+):(\d+): (.+)$/.exec(firstLine);
    const line = lines.findIndex(text => /^\s*import\s+/.test(text));
    if (imported && line >= 0) {
      return {line, start: 0, end: lines[line].length, message: `Imported module: ${firstLine}`};
    }
    return null;
  }
  const line = Math.min(lines.length - 1, Math.max(0, Number(match[1]) - 1));
  const chars = Array.from(lines[line]);
  const offset = Math.min(chars.length, Math.max(0, Number(match[2]) - 1));
  const start = chars.slice(0, offset).join('').length;
  return {line, start, end: start + (chars[offset]?.length || 0), message: match[3]};
}

module.exports = {parseDiagnostic};
