import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const compiler = resolve(process.argv[2] ?? 'build/zc');
const root = mkdtempSync(join(tmpdir(), 'zc lsp '));
const project = join(root, 'project');
const standalone = pathToFileURL(join(root, 'untitled.z')).href;
const uri = pathToFileURL(join(project, 'src', 'main.z')).href;

function frame(message) {
  const body = typeof message === 'string' ? message : JSON.stringify({ jsonrpc: '2.0', ...message });
  return `Content-Length: ${Buffer.byteLength(body)}\r\n\r\n${body}`;
}

function decode(buffer) {
  const replies = [];
  while (buffer.length) {
    const header = buffer.indexOf('\r\n\r\n');
    assert.ok(header >= 0);
    const length = /^Content-Length: (\d+)$/.exec(buffer.subarray(0, header).toString());
    assert.ok(length);
    const end = header + 4 + Number(length[1]);
    assert.ok(end <= buffer.length);
    replies.push(JSON.parse(buffer.subarray(header + 4, end).toString()));
    buffer = buffer.subarray(end);
  }
  return replies;
}

function run(messages, status = 0, args = []) {
  const result = spawnSync(compiler, ['lsp', ...args], { input: messages.map(frame).join(''), timeout: 15000 });
  assert.ifError(result.error);
  assert.equal(result.status, status, result.stderr.toString());
  return decode(result.stdout);
}

function request(id, method) {
  return { id, method };
}

function notification(method, params) {
  return { method: `textDocument/${method}`, params };
}

function diagnostics(response, document, version) {
  assert.equal(response.method, 'textDocument/publishDiagnostics');
  assert.equal(response.params.uri, document);
  assert.equal(response.params.version, version);
  return response.params.diagnostics;
}

try {
  mkdirSync(join(project, 'src'), { recursive: true });
  mkdirSync(join(project, 'include'));
  writeFileSync(join(project, 'project.zproj'), '[project]\nname = fixture\n[build]\ninclude_dirs = include\n');
  writeFileSync(join(project, 'include', 'extra.h'), '#define EXPECTED 7\n');
  writeFileSync(join(project, 'include', 'native.h'), [
    'int abs(int value);',
    '/**',
    ' * @brief Get the magnitude of an integer.',
    ' * @param[in] value The input integer.',
    ' * @return The nonnegative magnitude.',
    ' *',
    '# Details',
    'Use this for signed integers.',
    ' */',
    'int abs(int value);',
    '/// Get the magnitude of a long.',
    '/// @note The result has type `long`.',
    'long labs(long value);',
    '',
  ].join('\n'));
  const nativeConfig = join(project, 'src', 'native.zgen');
  const binding = `[bindgen]\nmodule = fixture::native\nheaders = native.h\ninclude_dirs = ${join(project, 'include')}\n`;
  writeFileSync(nativeConfig, binding);
  const withoutDocs = spawnSync(compiler, ['bindgen', nativeConfig, '--stdout'], { encoding: 'utf8' });
  assert.equal(withoutDocs.status, 0, withoutDocs.stderr);
  assert.doesNotMatch(withoutDocs.stdout, /Get the magnitude/);
  writeFileSync(nativeConfig, `${binding}import_docs = true\n`);
  const withDocs = spawnSync(compiler, ['bindgen', nativeConfig, '--stdout'], { encoding: 'utf8' });
  assert.equal(withDocs.status, 0, withDocs.stderr);
  assert.match(withDocs.stdout, /@brief Get the magnitude of an integer\./);
  writeFileSync(nativeConfig, `${binding}import_docs = true\nimport_macros = true\n`);
  writeFileSync(join(project, 'src', 'helper.z'), 'int answer(void) { return 7; }\n');
  writeFileSync(join(project, 'src', 'geom.z'),
    '// A point in the plane.\nstruct Point {\n    int x;\n    int y;\n};\n\n// Squared length.\nint Point::norm2() { return self->x * self->x + self->y * self->y; }\n' +
    'static Point Point::origin() { return (Point){0, 0}; }\n');
  writeFileSync(join(project, 'src', 'unrelated.z'), 'struct Point { int other; };\n');
  const valid = 'import helper;\ncdep "extra.h";\nint c::main(void) { return helper::answer() != c::EXPECTED; }\n';
  writeFileSync(join(project, 'src', 'main.z'), valid);
  const built = spawnSync(compiler, ['build', project], { encoding: 'utf8' });
  assert.equal(built.status, 0, built.stderr);

  const syntaxError = 'int f(void) {\n  /* 😀 */ int x = ;\n}\n';
  const cError = 'int f(void) {\n  /* 😀 */ return missing;\n}\n';
  const replies = run([
    request('early', 'shutdown'),
    '{',
    request('init', 'initialize'),
    { method: 'initialized' },
    request(2, 'textDocument/nonexistent'),
    notification('didOpen', { textDocument: { uri, version: 1, text: valid } }),
    notification('didOpen', { textDocument: { uri: standalone, version: 1, text: syntaxError } }),
    notification('didChange', { textDocument: { uri: standalone, version: 2 }, contentChanges: [{ text: cError }] }),
    notification('didSave', { textDocument: { uri: standalone } }),
    notification('didChange', { textDocument: { uri: standalone, version: 3 }, contentChanges: [{ text: 'int f(void) { return 0; }\n' }] }),
    notification('didClose', { textDocument: { uri: standalone } }),
    request(3, 'shutdown'),
    { method: 'exit' },
  ]);
  assert.equal(replies.length, 11);
  assert.equal(replies[0].id, 'early');
  assert.equal(replies[0].error.code, -32002);
  assert.equal(replies[1].error.code, -32700);
  assert.equal(replies[2].id, 'init');
  assert.deepEqual(replies[2].result.capabilities.textDocumentSync, { openClose: true, change: 1, save: true });
  assert.equal(replies[3].error.code, -32601);
  assert.deepEqual(diagnostics(replies[4], uri, 1), []);
  const [zError] = diagnostics(replies[5], standalone, 1);
  assert.match(zError.message, /expected expression/);
  assert.deepEqual(zError.range.start, { line: 1, character: syntaxError.split('\n')[1].indexOf(';') });
  const errors = diagnostics(replies[6], standalone, 2);
  assert.match(errors[0].message, /undeclared identifier `missing`/);
  assert.deepEqual(errors[0].range.start, { line: 1, character: cError.split('\n')[1].indexOf('missing') });
  assert.deepEqual(diagnostics(replies[7], standalone, undefined), errors);
  assert.deepEqual(diagnostics(replies[8], standalone, 3), []);
  assert.deepEqual(diagnostics(replies[9], standalone, undefined), []);
  assert.deepEqual(replies[10], { jsonrpc: '2.0', id: 3, result: null });
  const stdioReplies = run([
    request('init', 'initialize'),
    request(3, 'shutdown'),
    { method: 'exit' },
  ], 0, ['--stdio']);
  assert.deepEqual(stdioReplies, [replies[2], replies[10]]);
  assert.deepEqual(run([{ method: 'exit' }], 1), []);

  // Go to definition, and C diagnostic columns mapped past mangled names.
  const source = 'import helper;\nint twice(int value) {\n  int local = value * 2;\n  return local + helper::answer();\n}\n' +
    'int c::main(void) { return helper::answer() + twice(missing); }\n';
  const lines = source.split('\n');
  const at = (line, text) => ({ line, character: lines[line].indexOf(text) });
  const definition = (id, position) => ({ id, method: 'textDocument/definition', params: { textDocument: { uri }, position } });
  const navigation = run([
    request('init', 'initialize'),
    notification('didOpen', { textDocument: { uri, version: 1, text: source } }),
    definition(4, at(3, 'local')),
    definition(5, at(2, 'value')),
    definition(6, at(3, 'answer')),
    definition(7, at(5, 'twice')),
    definition(8, at(3, 'return')),
    request(9, 'shutdown'),
    { method: 'exit' },
  ]);
  assert.equal(navigation[0].result.capabilities.definitionProvider, true);
  const [mapped] = diagnostics(navigation[1], uri, 1);
  assert.match(mapped.message, /undeclared identifier `missing`/);
  assert.deepEqual(mapped.range.start, at(5, 'missing'));
  const target = (reply) => ({ uri: reply.result.uri, ...reply.result.range.start });
  assert.deepEqual(target(navigation[2]), { uri, ...at(2, 'local') });
  assert.deepEqual(target(navigation[3]), { uri, ...at(1, 'value') });
  assert.deepEqual(target(navigation[4]), { uri: pathToFileURL(join(project, 'src', 'helper.z')).href, line: 0, character: 4 });
  assert.deepEqual(target(navigation[5]), { uri, ...at(1, 'twice') });
  assert.equal(navigation[6].result, null);

  // Test blocks are checked like functions.
  const tested = 'int c::main(void) { return 0; }\ntest "sums" {\n  int total = 3;\n  expect(total == nope);\n}\n';
  const testLines = tested.split('\n');
  const inTest = run([
    request('init', 'initialize'),
    notification('didOpen', { textDocument: { uri, version: 1, text: tested } }),
    definition(4, { line: 3, character: testLines[3].indexOf('total') }),
    request(5, 'shutdown'),
    { method: 'exit' },
  ]);
  const [testError] = diagnostics(inTest[1], uri, 1);
  assert.match(testError.message, /undeclared identifier `nope`/);
  assert.deepEqual(testError.range.start, { line: 3, character: testLines[3].indexOf('nope') });
  assert.deepEqual(target(inTest[2]), { uri, line: 2, character: testLines[2].indexOf('total') });

  // Later declarators of a multi-declaration, including prefix array types.
  const multi = 'int c::main(void) {\n  int[] xs = {1}, ys = {2, 3};\n  int a = 1, *b = &a;\n  return ys[1] + *b;\n}\n';
  const multiLines = multi.split('\n');
  const multiNav = run([
    request('init', 'initialize'),
    notification('didOpen', { textDocument: { uri, version: 1, text: multi } }),
    definition(4, { line: 3, character: multiLines[3].indexOf('ys') }),
    definition(5, { line: 3, character: multiLines[3].indexOf('b;') }),
    request(6, 'shutdown'),
    { method: 'exit' },
  ]);
  assert.deepEqual(target(multiNav[2]), { uri, line: 1, character: multiLines[1].indexOf('ys') });
  assert.deepEqual(target(multiNav[3]), { uri, line: 2, character: multiLines[2].indexOf('b =') });

  // Hover and completion.
  const rich = 'import helper;\nimport geom;\nstruct Acc { int total; };\nvoid Acc::add(int n) { self->total += n; }\n' +
    '// Doubles a value.\nint twice(int value) {\n  geom::Point p = {1, 2};\n  int local = value * 2;\n' +
    '  return local + p.norm2() + helper::answer();\n}\n';
  const richLines = rich.split('\n');
  const pos = (line, text, delta = 0) => ({ line, character: richLines[line].indexOf(text) + delta });
  const query = (id, method, position) => ({ id, method: `textDocument/${method}`, params: { textDocument: { uri }, position } });
  const memberTrigger = (id, line, character, triggerCharacter) => ({
    ...query(id, 'completion', { line, character }),
    params: { textDocument: { uri }, position: { line, character }, context: { triggerKind: 2, triggerCharacter } },
  });
  const editing = 'import geom as g;\nstruct Size { int width, height; };\nint Size::area() { return self->width * self->height; }\n' +
    'prop int Size::perimeter { return 2 * (self->width + self->height); }\n' +
    'void draw(g::Point *point) {\n  Size size = {1, 2};\n  size.\n  point->\n';
  const smart = run([
    request('init', 'initialize'),
    notification('didOpen', { textDocument: { uri, version: 1, text: rich } }),
    query(4, 'hover', pos(7, 'value')),
    query(5, 'hover', pos(6, 'Point')),
    query(6, 'hover', pos(5, 'value')),
    query(7, 'completion', pos(8, 'norm2')),
    query(8, 'completion', pos(6, 'Point')),
    query(9, 'completion', pos(3, 'total')),
    query(10, 'completion', pos(7, 'int')),
    query(11, 'hover', pos(8, 'answer')),
    { id: 16, method: 'textDocument/documentSymbol', params: { textDocument: { uri } } },
    query(17, 'signatureHelp', pos(8, 'answer(' , 'answer('.length)),
    { id: 18, method: 'textDocument/references', params: { textDocument: { uri }, position: pos(7, 'local'), context: { includeDeclaration: true } } },
    { id: 19, method: 'textDocument/rename', params: { textDocument: { uri }, position: pos(7, 'local'), newName: 'sum' } },
    { id: 20, method: 'workspace/symbol', params: { query: 'twice' } },
    { id: 13, method: 'textDocument/formatting', params: { textDocument: { uri }, options: { tabSize: 4, insertSpaces: true } } },
    notification('didChange', { textDocument: { uri, version: 2 }, contentChanges: [{ text: editing }] }),
    memberTrigger(14, 6, '  size.'.length, '.'),
    memberTrigger(15, 7, '  point->'.length, '>'),
    request(12, 'shutdown'),
    { method: 'exit' },
  ]);
  const caps = smart[0].result.capabilities;
  assert.equal(caps.hoverProvider, true);
  assert.equal(caps.documentSymbolProvider, true);
  assert.equal(caps.referencesProvider, true);
  assert.equal(caps.renameProvider, true);
  assert.equal(caps.workspaceSymbolProvider, true);
  assert.deepEqual(caps.signatureHelpProvider.triggerCharacters, ['(', ',']);
  assert.deepEqual(caps.completionProvider.triggerCharacters, ['.', ':', '>']);
  const byId = (id) => smart.find((reply) => reply.id === id);
  const docSyms = byId(16).result.map((s) => `${s.name}:${s.kind}`);
  assert.ok(docSyms.includes('Acc:23'));
  assert.ok(docSyms.includes('Acc::add:6'));
  assert.ok(docSyms.includes('twice:12'));
  assert.equal(byId(18).result.length, 2);
  assert.ok(byId(17).result && byId(17).result.signatures[0].label.includes('answer'));
  assert.equal(byId(19).result.changes[uri].length, 2);
  assert.ok(byId(19).result.changes[uri].every((e) => e.newText === 'sum'));
  assert.ok(byId(20).result.some((s) => s.name === 'twice' && s.kind === 12));
  assert.equal(byId(4).result.contents.kind, 'markdown');
  assert.equal(byId(4).result.contents.value, '```zc\nint value\n```');
  const pointHover = byId(5).result.contents.value;
  assert.match(pointHover, /^```zc\nstruct Point \{\n    int x;\n    int y;\n\};\n```/);
  assert.match(pointHover, /A point in the plane\./);
  assert.match(pointHover, /\*geom\.z:2\*/);
  assert.equal(byId(11).result.contents.value.split('\n')[1], 'int answer(void)');
  const labels = (id) => byId(id).result.map((item) => item.label);
  assert.deepEqual(labels(7).sort(), ['norm2', 'x', 'y']);
  assert.equal(byId(7).result.find((item) => item.label === 'norm2').kind, 2);
  assert.deepEqual(labels(14).sort(), ['area', 'height', 'perimeter', 'width']);
  assert.equal(byId(14).result.find((item) => item.label === 'height').kind, 5);
  assert.equal(byId(14).result.find((item) => item.label === 'perimeter').kind, 5);
  assert.deepEqual(labels(15).sort(), ['norm2', 'x', 'y']);
  assert.ok(labels(8).includes('Point'));
  assert.deepEqual(labels(9).sort(), ['add', 'total']);
  const scope = labels(10);
  for (const name of ['p', 'value', 'twice', 'Acc', 'helper', 'geom', 'return']) assert.ok(scope.includes(name), name);
  assert.ok(!scope.includes('local'));
  assert.equal(caps.documentFormattingProvider, true);
  const [edit] = byId(13).result;
  assert.deepEqual(edit.range.start, { line: 0, character: 0 });
  assert.equal(edit.newText, rich.replaceAll('\n  ', '\n    '));

  const documented = 'import native;\n' +
    '/*! \\brief Local documentation.\n * \\warning The value is not clamped.\n */\n' +
    'int identity(int n) { return n; }\n' +
    'int f() { return identity(native::abs(-3)) + native::labs(-4); }\n';
  const call = documented.split('\n')[5];
  const docs = run([
    request('init', 'initialize'),
    notification('didOpen', { textDocument: { uri, version: 1, text: documented } }),
    ...['identity', 'abs', 'labs'].map((name, i) => query(20 + i, 'hover', {
      line: 5, character: name === 'abs' ? call.indexOf('::abs') + 2 : call.indexOf(name),
    })),
    request(23, 'shutdown'),
    { method: 'exit' },
  ]);
  const hoverDocs = (id) => docs.find((reply) => reply.id === id).result.contents.value;
  assert.match(hoverDocs(20), /Local documentation\.\n\n\*\*Warning:\*\* The value is not clamped\./);
  assert.match(hoverDocs(21), /Get the magnitude of an integer\./);
  assert.match(hoverDocs(21), /\*\*Parameter `value` \[in\]:\*\* The input integer\./);
  assert.match(hoverDocs(21), /\*\*Returns:\*\* The nonnegative magnitude\./);
  assert.match(hoverDocs(21), /# Details\nUse this for signed integers\./);
  assert.match(hoverDocs(22), /Get the magnitude of a long\.\n\n\*\*Note:\*\* The result has type `long`\./);

  const loops = 'struct P { int x; int y; };\nint f(P[:] ps) {\n    int t = 0;\n    for (P p in ps) t += p.x;\n' +
    '    for (auto (i, q) : enumerate(ps)) t += q.y + (int)i;\n    auto g = fn(P r) { return r.x; };\n    return t;\n}\n';
  const loopLines = loops.split('\n');
  const loopAt = (id, line, text, method = 'completion') => ({
    id, method: `textDocument/${method}`,
    params: { textDocument: { uri }, position: { line, character: loopLines[line].indexOf(text) } },
  });
  const loopReplies = run([
    request('init', 'initialize'),
    notification('didOpen', { textDocument: { uri, version: 1, text: loops } }),
    loopAt(30, 3, 'p.x', 'definition'),
    loopAt(31, 4, 'i;', 'definition'),
    loopAt(32, 5, 'r.x', 'definition'),
    request(33, 'shutdown'),
    { method: 'exit' },
  ]);
  const defLine = (id) => loopReplies.find((reply) => reply.id === id).result?.range.start.line;
  assert.equal(defLine(30), 3);
  assert.equal(defLine(31), 4);
  assert.equal(defLine(32), 5);

  const library = join(root, 'doc-library');
  const prefix = join(root, 'prefix');
  const libDir = join(prefix, 'lib', 'z');
  mkdirSync(join(library, 'src'), { recursive: true });
  writeFileSync(join(library, 'project.zproj'),
    `[project]\nname = doclib\ntarget = lib\n[build]\ninclude_dirs = ${join(project, 'include')}\n`);
  writeFileSync(join(library, 'src', 'native.zgen'), `${binding.replace('fixture::', 'doclib::')}import_docs = true\n`);
  const api = join(library, 'src', 'api.z');
  writeFileSync(api, '/// Private implementation detail.\nstatic int hidden() { return 800; }\n' +
    '/** @brief The published answer. */\nint answer() { return hidden() + 42; }\n' +
    '/// A documented counter.\nstruct Counter { int value; };\n' +
    '/// Create a fresh counter.\nstatic Counter Counter::zero() { return (Counter){0}; }\n');
  const old = join(library, 'src', 'old.z');
  writeFileSync(old, '/// No longer documented after reinstall.\nint old() { return 0; }\n');
  function command(...args) {
    const result = spawnSync(compiler, args, { encoding: 'utf8' });
    assert.ifError(result.error);
    assert.equal(result.status, 0, result.stderr + result.stdout);
  }
  command('build', library);
  // A [deps] path package: hover and go to definition reach its sources.
  const depApp = join(root, 'dep-app');
  mkdirSync(join(depApp, 'src'), { recursive: true });
  writeFileSync(join(depApp, 'project.zproj'),
    `[project]\nname = depapp\ntarget = exe\n[deps]\ndoclib = path:${library}\n`);
  const depMain = join(depApp, 'src', 'main.z');
  const depText = 'import doclib::api;\nint c::main() { return api::answer(); }\n';
  writeFileSync(depMain, depText);
  command('build', depApp);
  const depUri = pathToFileURL(depMain).href;
  const depCol = depText.split('\n')[1].indexOf('answer');
  const depReplies = run([
    request('init', 'initialize'),
    notification('didOpen', { textDocument: { uri: depUri, version: 1, text: depText } }),
    { id: 40, method: 'textDocument/hover', params: { textDocument: { uri: depUri }, position: { line: 1, character: depCol } } },
    { id: 41, method: 'textDocument/definition', params: { textDocument: { uri: depUri }, position: { line: 1, character: depCol } } },
    request(42, 'shutdown'),
    { method: 'exit' },
  ]);
  const depReply = (id) => depReplies.find((reply) => reply.id === id).result;
  assert.match(depReply(40)?.contents.value ?? '', /int answer\(\)[\s\S]*The published answer\./);
  assert.equal(depReply(41)?.uri, pathToFileURL(api).href);
  assert.equal(depReply(41)?.range.start.line, 3);

  // A [deps] package built in the zc cache, with no project.zproj beside its
  // build directory: the language server reads the API docs the build wrote.
  writeFileSync(join(library, '.gitignore'), 'build/\n');
  writeFileSync(join(library, 'src', 'plain.z'), 'int plain(int x) { return x; }\n');
  const git = (...args) => {
    const result = spawnSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', '-c', 'commit.gpgsign=false', ...args],
      { cwd: library, encoding: 'utf8' });
    assert.equal(result.status, 0, result.stderr);
  };
  git('init', '-q');
  git('add', '-A');
  git('commit', '-qm', 'v1');
  git('tag', 'v1');
  const cachedApp = join(root, 'cached-app');
  mkdirSync(join(cachedApp, 'src'), { recursive: true });
  writeFileSync(join(cachedApp, 'project.zproj'),
    `[project]\nname = cachedapp\ntarget = exe\n[deps]\ndoclib = git:file://${library}#v1\n`);
  const cachedMain = join(cachedApp, 'src', 'main.z');
  const cachedText = 'import doclib::api;\nimport doclib::plain;\n' +
    'int c::main() { return api::answer() + plain::plain(0); }\n';
  writeFileSync(cachedMain, cachedText);
  const cachedBuild = spawnSync(compiler, ['build', cachedApp],
    { encoding: 'utf8', env: { ...process.env, ZC_CACHE: join(root, 'cache') } });
  assert.equal(cachedBuild.status, 0, cachedBuild.stderr + cachedBuild.stdout);
  const cachedUri = pathToFileURL(cachedMain).href;
  const cachedAt = (name) => ({ line: 2, character: cachedText.split('\n')[2].indexOf(name) });
  const cachedReplies = run([
    request('init', 'initialize'),
    notification('didOpen', { textDocument: { uri: cachedUri, version: 1, text: cachedText } }),
    { id: 50, method: 'textDocument/hover', params: { textDocument: { uri: cachedUri }, position: cachedAt('answer') } },
    { id: 51, method: 'textDocument/definition', params: { textDocument: { uri: cachedUri }, position: cachedAt('answer') } },
    { id: 53, method: 'textDocument/hover', params: { textDocument: { uri: cachedUri }, position: cachedAt('plain(0)') } },
    request(54, 'shutdown'),
    { method: 'exit' },
  ]);
  const cachedReply = (id) => cachedReplies.find((reply) => reply.id === id).result;
  assert.match(cachedReply(50)?.contents.value ?? '', /int answer\(\)[\s\S]*The published answer\./);
  assert.match(cachedReply(51)?.uri ?? '', /\/doc\/doclib\/doclib\.api\.z$/);
  assert.doesNotMatch(readFileSync(new URL(cachedReply(51).uri), 'utf8'), /hidden/);
  const nativeDoc = new URL('doclib.native.z', cachedReply(51).uri);
  assert.match(readFileSync(nativeDoc, 'utf8'), /The input integer\.[\s\S]*int abs\(int value\)/);
  assert.match(cachedReply(53)?.contents.value ?? '', /int plain\(int x\)/);
  command('install', library, `--prefix=${prefix}`);
  const docDir = join(libDir, 'doc', 'doclib');
  const apiDoc = join(docDir, 'doclib.api.z');
  const oldDoc = join(docDir, 'doclib.old.z');
  assert.ok(existsSync(oldDoc));
  assert.doesNotMatch(readFileSync(apiDoc, 'utf8'), /hidden|return hidden|Private implementation/);
  writeFileSync(old, 'int old() { return 0; }\n');
  command('install', library, `--prefix=${prefix}`);
  assert.ok(!existsSync(oldDoc));
  rmSync(library, { recursive: true });

  writeFileSync(join(project, 'project.zproj'), `[project]\nname = fixture\n[build]\ndylib_dirs = ${libDir}\n`);
  const consumer = 'import doclib::api;\nimport doclib::native as imported;\n' +
    'int f() { api::Counter c = api::Counter::zero(); return c.value + api::answer() + imported::abs(-3); }\n';
  const installed = run([
    request('init', 'initialize'),
    notification('didOpen', { textDocument: { uri, version: 1, text: consumer } }),
    ...['answer', 'abs', 'Counter', 'zero'].map((name, i) => query(30 + i, 'hover', {
      line: 2, character: consumer.split('\n')[2].indexOf(name),
    })),
    request(34, 'shutdown'),
    { method: 'exit' },
  ]);
  const installedHover = (id) => installed.find((reply) => reply.id === id).result?.contents.value;
  assert.match(installedHover(30), /int answer\(\)[\s\S]*The published answer\./);
  assert.match(installedHover(31), /int abs\(int value\)[\s\S]*\*\*Parameter `value` \[in\]:\*\* The input integer\./);
  assert.match(installedHover(32), /struct Counter[\s\S]*A documented counter\./);
  assert.match(installedHover(33), /Counter::zero\(\)[\s\S]*Create a fresh counter\./);
  command('uninstall', 'doclib', `--prefix=${prefix}`);
  assert.ok(!existsSync(apiDoc));
  assert.ok(!existsSync(join(docDir, 'doclib.native.z')));
} finally {
  rmSync(root, { recursive: true, force: true });
}
