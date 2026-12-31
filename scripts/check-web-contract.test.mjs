import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { deflateRawSync } from 'node:zlib';
import { complaint, standIns, stated, zipEntry } from './check-web-contract.mjs';

const file = (text) => [{ path: 'a.ts', text }];

test('the stand-ins of the repository are found and agree with each other', () => {
  const found = stated(standIns());
  assert.ok(found.some((entry) => entry.path === 'scripts/fake-instance.mjs'));
  assert.ok(found.some((entry) => entry.path.startsWith('linux/test/e2e/')));
  assert.equal(new Set(found.map((entry) => entry.api)).size, 1, JSON.stringify(found));
});

test('a stand-in behind the staged app is named with its line', () => {
  const message = complaint({ version: '4.0.2', web_client_api: 2 }, file("x\n{ web_client_api: 1 }\n['builtin', 2]"));
  assert.match(message, /speaks web_client_api 2/);
  assert.match(message, /a\.ts:2 says 1\./);
});

test('agreement is silent; finding nothing is not agreement', () => {
  assert.equal(complaint({ web_client_api: 2 }, file('web_client_api: 2')), null);
  assert.match(complaint({ web_client_api: 2 }, file('nothing')), /no longer finds them/);
  assert.match(complaint({}, file('web_client_api: 2')), /does not say/);
});

/** A zip as the release tool writes it: local entries, central directory, end record. */
function zipOf(entries, { method = 8, comment = '' } = {}) {
  const locals = [];
  const central = [];
  let offset = 0;
  for (const [name, content] of entries) {
    const data = method === 8 ? deflateRawSync(content) : Buffer.from(content);
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(method, 8);
    local.writeUInt32LE(data.length, 18);
    local.writeUInt32LE(Buffer.byteLength(content), 22);
    local.writeUInt16LE(Buffer.byteLength(name), 26);
    const record = Buffer.alloc(46);
    record.writeUInt32LE(0x02014b50, 0);
    record.writeUInt16LE(method, 10);
    record.writeUInt32LE(data.length, 20);
    record.writeUInt32LE(Buffer.byteLength(content), 24);
    record.writeUInt16LE(Buffer.byteLength(name), 28);
    record.writeUInt32LE(offset, 42);
    locals.push(local, Buffer.from(name), data);
    central.push(record, Buffer.from(name));
    offset += 30 + Buffer.byteLength(name) + data.length;
  }
  const directory = Buffer.concat(central);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(entries.length, 10);
  end.writeUInt32LE(directory.length, 12);
  end.writeUInt32LE(offset, 16);
  end.writeUInt16LE(Buffer.byteLength(comment), 20);
  return Buffer.concat([...locals, directory, end, Buffer.from(comment)]);
}

const manifestText = '{\r\n  "version": "4.0.2",\r\n  "web_client_api": 2\r\n}\r\n';

test('the manifest is read from stored and deflated entries, also behind others and a comment', () => {
  for (const method of [0, 8]) {
    const zip = zipOf([['app/index.html', '<p>'], ['manifest.json', manifestText]], { method, comment: 'built' });
    assert.equal(zipEntry(zip, 'manifest.json').toString(), manifestText);
  }
});

test('a damaged, foreign or oversized zip is refused', () => {
  const zip = zipOf([['manifest.json', manifestText]]);
  assert.throws(() => zipEntry(Buffer.from('not a zip'), 'manifest.json'), /not a zip/);
  assert.throws(() => zipEntry(zip.subarray(0, zip.length - 30), 'manifest.json'), /not a zip/);
  assert.throws(() => zipEntry(zip, 'other.json'), /holds no other\.json/);
  assert.throws(() => zipEntry(zip, 'manifest.json', 10), /larger than 10/);
});

test('a quoted key is seen, and Windows line ends keep the line numbers', () => {
  const found = stated(file(`a\r\n{ 'web_client_api': 1 }\r\n{ "web_client_api": 3 }\r\n`));
  assert.deepEqual(found.map((entry) => [entry.line, entry.api]), [[2, 1], [3, 3]]);
});

test('run as a program: from a path with spaces, through a linked folder, and with bad input', (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'web contract '));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const script = fileURLToPath(new URL('./check-web-contract.mjs', import.meta.url));
  const run = (path, ...args) => spawnSync(process.execPath, [path, ...args], { encoding: 'utf8' });
  const spoken = stated(standIns())[0].api;
  const good = join(dir, 'builtin.zip');
  writeFileSync(good, zipOf([['manifest.json', `{"version":"9.9.9","web_client_api":${spoken}}`]]));
  // A junction needs no rights on Windows; elsewhere the type is ignored.
  const link = join(dir, 'linked');
  symlinkSync(dirname(script), link, 'junction');
  for (const path of [script, join(link, 'check-web-contract.mjs')]) {
    const result = run(path, good);
    assert.equal(result.status, 0, result.stderr);
    assert.match(result.stdout, /like the staged web app 9\.9\.9/);
  }
  const broken = join(dir, 'broken.zip');
  writeFileSync(broken, 'not a zip');
  for (const zip of [join(dir, 'missing.zip'), broken]) {
    const result = run(script, zip);
    assert.equal(result.status, 1);
    assert.match(result.stderr, /^::error::The staged web app .* cannot be read: [^\n]*\n$/);
  }
});
