#!/usr/bin/env node
// The stand-in servers of the tests must speak the contract of the web app that
// is built in: a Talk release can raise `web_client_api`, and then every test
// that uses a stand-in fails on a refusal that does not name the cause.
//
//   node scripts/check-web-contract.mjs <staged builtin.zip>
import { readFileSync, readdirSync, realpathSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { inflateRawSync } from 'node:zlib';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const MANIFEST_LIMIT = 16 * 1024 * 1024;

/** One file of a zip, read through its central directory. No outside program: Windows runners have no `unzip`. */
export function zipEntry(zip, wanted, limit = MANIFEST_LIMIT) {
  // The end record is 22 bytes and may be followed by a comment of up to 64 KiB.
  let end = zip.length - 22;
  while (end >= 0 && end >= zip.length - 22 - 0xffff && zip.readUInt32LE(end) !== 0x06054b50) end -= 1;
  if (end < 0 || zip.readUInt32LE(end) !== 0x06054b50) throw new Error('it is not a zip file');
  let at = zip.readUInt32LE(end + 16);
  for (let left = zip.readUInt16LE(end + 10); left > 0; left -= 1) {
    if (zip.readUInt32LE(at) !== 0x02014b50) throw new Error('its directory is damaged');
    const [method, packed, size] = [zip.readUInt16LE(at + 10), zip.readUInt32LE(at + 20), zip.readUInt32LE(at + 24)];
    const nameLength = zip.readUInt16LE(at + 28);
    if (zip.toString('utf8', at + 46, at + 46 + nameLength) === wanted) {
      if (size > limit) throw new Error(`${wanted} is larger than ${limit} bytes`);
      const local = zip.readUInt32LE(at + 42);
      if (zip.readUInt32LE(local) !== 0x04034b50) throw new Error(`the entry of ${wanted} is damaged`);
      const start = local + 30 + zip.readUInt16LE(local + 26) + zip.readUInt16LE(local + 28);
      if (start + packed > zip.length) throw new Error(`${wanted} is cut off`);
      const data = zip.subarray(start, start + packed);
      if (method !== 0 && method !== 8) throw new Error(`${wanted} is packed with method ${method}, which this check does not read`);
      const out = method === 8 ? inflateRawSync(data, { maxOutputLength: limit }) : data;
      if (out.length !== size) throw new Error(`${wanted} does not have the size the directory states`);
      return out;
    }
    at += 46 + nameLength + zip.readUInt16LE(at + 30) + zip.readUInt16LE(at + 32);
  }
  throw new Error(`it holds no ${wanted}`);
}

/** The files that answer as a server, or state what the built-in app speaks. */
export function standIns() {
  const e2e = readdirSync(join(root, 'linux/test/e2e'))
    .filter((name) => name.endsWith('.e2e.ts'))
    .map((name) => `linux/test/e2e/${name}`);
  return ['scripts/fake-instance.mjs', ...e2e].map((path) => ({ path, text: readFileSync(join(root, path), 'utf8') }));
}

/** Every contract number the files state: `{ path, line, api }`. */
export function stated(files) {
  return files.flatMap(({ path, text }) => text.split('\n').flatMap((content, index) =>
    [...content.matchAll(/(?:\bweb_client_api["']?\s*:|'builtin',)\s*(\d+)/g)].map((found) => ({ path, line: index + 1, api: Number(found[1]) }))));
}

/** What to tell a person, or null when everything agrees. */
export function complaint(manifest, files) {
  const found = stated(files);
  if (!Number.isInteger(manifest?.web_client_api)) return 'The staged web app does not say which web_client_api it speaks.';
  if (found.length === 0) return 'No stand-in server states a web_client_api: this check no longer finds them (scripts/check-web-contract.mjs).';
  const wrong = found.filter((entry) => entry.api !== manifest.web_client_api);
  if (wrong.length === 0) return null;
  return `The staged web app ${manifest.version} speaks web_client_api ${manifest.web_client_api}, but the tests say otherwise: `
    + `${wrong.map((entry) => `${entry.path}:${entry.line} says ${entry.api}`).join(', ')}. `
    + 'Change those numbers, and move REAL_SERVER_TAG and REAL_SERVER_REV to a Talk release that speaks the same.';
}

// Compared as real paths: started through a symlinked folder it must still run.
if (process.argv[1] && realpathSync(process.argv[1]) === realpathSync(fileURLToPath(import.meta.url))) {
  const fail = (message) => {
    process.stderr.write(`::error::${message}\n`);
    process.exit(1);
  };
  const zip = process.argv[2];
  if (!zip) fail('usage: check-web-contract.mjs <staged builtin.zip>');
  let manifest;
  try {
    manifest = JSON.parse(zipEntry(readFileSync(zip), 'manifest.json').toString('utf8'));
  } catch (error) {
    fail(`The staged web app ${zip} cannot be read: ${error.message.replaceAll('\n', ' ')}`);
  }
  const message = complaint(manifest, standIns());
  if (message) fail(message);
  process.stdout.write(`The stand-in servers speak web_client_api ${manifest.web_client_api}, like the staged web app ${manifest.version}.\n`);
}
