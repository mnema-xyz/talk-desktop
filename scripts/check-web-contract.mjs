#!/usr/bin/env node
// The stand-in servers of the tests must speak the contract of the web app that
// is built in: a Talk release can raise `web_client_api`, and then every test
// that uses a stand-in fails on a refusal that does not name the cause.
//
//   node scripts/check-web-contract.mjs <staged builtin.zip>
import { execFileSync } from 'node:child_process';
import { readFileSync, readdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');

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
    [...content.matchAll(/(?:web_client_api:|'builtin',)\s*(\d+)/g)].map((found) => ({ path, line: index + 1, api: Number(found[1]) }))));
}

/** What to tell a person, or null when everything agrees. */
export function complaint(manifest, files) {
  const found = stated(files);
  if (!Number.isInteger(manifest.web_client_api)) return 'The staged web app does not say which web_client_api it speaks.';
  if (found.length === 0) return 'No stand-in server states a web_client_api: this check no longer finds them (scripts/check-web-contract.mjs).';
  const wrong = found.filter((entry) => entry.api !== manifest.web_client_api);
  if (wrong.length === 0) return null;
  return `The staged web app ${manifest.version} speaks web_client_api ${manifest.web_client_api}, but the tests say otherwise: `
    + `${wrong.map((entry) => `${entry.path}:${entry.line} says ${entry.api}`).join(', ')}. `
    + 'Change those numbers, and move REAL_SERVER_TAG and REAL_SERVER_REV to a Talk release that speaks the same.';
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const zip = process.argv[2];
  if (!zip) throw new Error('usage: check-web-contract.mjs <staged builtin.zip>');
  const manifest = JSON.parse(execFileSync('unzip', ['-p', zip, 'manifest.json'], { encoding: 'utf8', maxBuffer: 16 * 1024 * 1024 }));
  const message = complaint(manifest, standIns());
  if (message) {
    process.stderr.write(`::error::${message}\n`);
    process.exit(1);
  }
  process.stdout.write(`The stand-in servers speak web_client_api ${manifest.web_client_api}, like the staged web app ${manifest.version}.\n`);
}
