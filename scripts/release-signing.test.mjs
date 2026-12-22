import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, join } from 'node:path';
import { test } from 'node:test';

// The macOS signing steps of desktop-release.yml run nowhere but in a release and its rehearsal.
// These tests take the scripts out of the workflow and run them, so a pull request sees them too.
const release = readFileSync(new URL('../.github/workflows/desktop-release.yml', import.meta.url), 'utf8').replaceAll('\r\n', '\n');
const APPLE = ['APPLE_CERTIFICATE', 'APPLE_CERTIFICATE_PASSWORD', 'APPLE_SIGNING_IDENTITY', 'APPLE_API_KEY', 'APPLE_API_ISSUER', 'APPLE_API_KEY_P8'];
// The Windows runners spell the variable `Path`; a second `PATH` key would be ignored or shadow it.
const pathKey = Object.keys(process.env).find((k) => k.toUpperCase() === 'PATH') ?? 'PATH';

/** One step of the workflow as text, from its name to the next step or comment at that level. */
function step(name) {
  const start = release.indexOf(`      - name: ${name}\n`);
  assert.notEqual(start, -1, `no step "${name}"`);
  const rest = release.slice(start + 1);
  const end = rest.search(/\n {0,6}\S/);
  return end === -1 ? rest : rest.slice(0, end);
}

/** The `run: |` script of a step, without its indentation. */
const script = (name) => step(name).split('        run: |\n')[1].replaceAll(/^ {10}/gm, '');

/** Runs a step's script the way the runner does; `node` (the Tauri CLI) is a stand-in that prints what it got. */
function run(name, env) {
  const root = mkdtempSync(join(tmpdir(), 'release-signing-'));
  const bin = join(root, 'bin');
  const program = join(root, 'target/aarch64-apple-darwin/release');
  mkdirSync(bin);
  mkdirSync(program, { recursive: true });
  writeFileSync(join(program, 'mnema-native-client-preview'), '');
  writeFileSync(join(bin, 'node'), '#!/usr/bin/env bash\necho "args: $*"\nenv | grep "^APPLE_" | cut -d= -f1 | sed "s/^/has: /"\nexit 0\n');
  chmodSync(join(bin, 'node'), 0o755);
  writeFileSync(join(root, 'step.sh'), script(name));
  writeFileSync(join(root, 'output'), '');
  writeFileSync(join(root, 'env'), '');
  const result = spawnSync('bash', ['-e', 'step.sh'], {
    cwd: root,
    env: { ...process.env, [pathKey]: `${bin}${delimiter}${process.env[pathKey]}`, GITHUB_OUTPUT: 'output', GITHUB_ENV: 'env', RUNNER_TEMP: '.', ...env },
    encoding: 'utf8',
  });
  const lines = (file) => readFileSync(join(root, file), 'utf8').split('\n').filter(Boolean);
  return { status: result.status, stdout: result.stdout, stderr: result.stderr, output: lines('output'), env: lines('env') };
}

const values = (names) => Object.fromEntries(APPLE.map((name) => [name, names.includes(name) ? 'set' : '']));
const decide = (event, names, signing = 'false') =>
  run('Decide how the app is signed', { GITHUB_EVENT_NAME: event, SIGNING_REHEARSAL: signing, ...values(names) });

test('a rehearsal signs the way a tag without Apple values does', () => {
  const tag = decide('push', []);
  const rehearsal = decide('workflow_dispatch', []);
  assert.equal(tag.status, 0, tag.stderr);
  assert.equal(rehearsal.status, 0, rehearsal.stderr);
  assert.deepEqual(tag.output, ['mode=adhoc']);
  assert.deepEqual(rehearsal.output, tag.output);
  assert.match(release, /\n {6}signing:\n(?: {8}.*\n)*? {8}default: false\n {8}type: boolean\n/, 'the signing rehearsal is asked for');
});

test('the signing rehearsal is opt-in and can never switch a tag', () => {
  assert.deepEqual(decide('workflow_dispatch', [], 'true').output, ['mode=rehearsal']);
  assert.deepEqual(decide('push', [], 'true').output, ['mode=adhoc']);
  assert.deepEqual(decide('push', APPLE).output, ['mode=release', 'notarized=1']);
  const partial = decide('push', APPLE.slice(1));
  assert.notEqual(partial.status, 0);
  assert.match(partial.stdout, /partly configured; missing: APPLE_CERTIFICATE\./);
  assert.deepEqual(partial.output, []);
});

// Tauri reads an empty APPLE_CERTIFICATE as a certificate, so the unsigned path must unset the values.
test('the unsigned path hands Tauri no Apple value and no signed configuration', () => {
  const name = 'Bundle the app from the tested executable';
  const unsigned = run(name, { SIGN_MODE: 'adhoc', ...values(['APPLE_SIGNING_IDENTITY']) });
  assert.equal(unsigned.status, 0, unsigned.stderr);
  assert.match(unsigned.stdout, /args: .*tauri\.js bundle --target aarch64-apple-darwin --bundles app --features /);
  assert.doesNotMatch(unsigned.stdout, /has: |signed\.conf/);
  assert.deepEqual(unsigned.env, ['MACOS_PLATFORM_SIGNED=0']);

  const signed = run(name, { SIGN_MODE: 'rehearsal', ...values(APPLE) });
  assert.equal(signed.status, 0, signed.stderr);
  assert.match(signed.stdout, /--config tauri\.macos\.signed\.conf\.json/);
  assert.match(signed.stdout, /has: APPLE_CERTIFICATE\n/);
  assert.doesNotMatch(signed.stdout, /has: APPLE_API_/, 'a rehearsal has nothing to notarize with');
  assert.deepEqual(signed.env, ['MACOS_PLATFORM_SIGNED=2']);
});

// tauri-macos-sign (keychain/identity.rs, CLI 2.13.0) looks for these names in the imported
// certificate and drops one without an organizational unit: "failed to resolve signing identity".
test('Tauri can resolve the throwaway identity', () => {
  const prefixes = ['iOS Distribution:', 'iPhone Distribution:', 'Apple Distribution:', 'Developer ID Application:', 'Mac App Distribution:', 'Apple Development:', 'iOS App Development:', 'iPhone Developer:', 'Mac Development:'];
  const config = script('Rehearsal, make a throwaway signing identity');
  const commonName = config.match(/^CN = (.+)$/m)?.[1] ?? '';
  assert.ok(prefixes.some((prefix) => commonName.startsWith(prefix)), `Tauri does not look for "${commonName}"`);
  assert.match(config, /^OU = \S+$/m, 'the certificate names no team');
  const identities = [...release.matchAll(/secrets\.APPLE_SIGNING_IDENTITY \|\| '([^']+)'/g)].map((m) => m[1]);
  assert.equal(identities.length, 2);
  for (const identity of identities) assert.ok(commonName.includes(identity), `"${identity}" does not name the certificate`);
});

test('Windows makes a throwaway certificate for a signing rehearsal only', () => {
  assert.match(step('Rehearsal, make a throwaway Authenticode certificate'), /\n {8}if: github\.event_name != 'push' && inputs\.signing\n/);
  assert.equal(release.split('REHEARSAL_SIGN_SHA1=').length, 2, 'only that step sets the thumbprint');
});

// These lines run only in a real release, after everything is built.
test('the release text says how the app is signed and what to do when it does not open', () => {
  const publish = script('Publish the release (draft until complete)');
  const lines = publish.slice(publish.indexOf('# What the notes say'), publish.indexOf('gh release create'));
  assert.ok(lines.length > 0);
  const text = (env) => {
    const result = spawnSync('bash', ['-euo', 'pipefail', '-c', `${lines}\nprintf '%s' "$notes"`], { env: { ...process.env, MACOS_NOTARIZED: '', WINDOWS_SIGNED: '', ...env }, encoding: 'utf8' });
    assert.equal(result.status, 0, result.stderr);
    return result.stdout.split('\n\n');
  };
  const [about, stuck, back, ...rest] = text({});
  assert.match(about, /The macOS app is not notarized: .* The Windows programs have no Authenticode signature\.$/);
  assert.match(stuck, /^If the app does not open, .*Task Manager \(Windows\) or Activity Monitor \(macOS\) and start it again\.$/);
  assert.match(back, /^Going back to an older version is possible, but .* Please report a problem first\.$/);
  assert.deepEqual(rest, []);
  assert.match(text({ MACOS_NOTARIZED: '1', WINDOWS_SIGNED: '1' })[0], /Developer ID and notarized\. .*carry an Authenticode signature\.$/);
});
