import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { test } from 'node:test';

const dir = new URL('../.github/workflows/', import.meta.url);
const workflows = readdirSync(dir).filter((name) => name.endsWith('.yml'));
const read = (name) => readFileSync(new URL(name, dir), 'utf8');

// One network blip while rustup fetches a channel manifest must not fail a run.
test('every workflow installs Rust through the retrying wrapper', () => {
  for (const name of workflows) {
    const lines = read(name).split('\n');
    lines.forEach((line, i) => {
      if (/^\s*(#|-?\s*name:)/.test(line)) return;
      assert.doesNotMatch(line, /\brustup toolchain install\b/, `${name}:${i + 1} calls rustup directly`);
    });
  }
  const wrapper = readFileSync(new URL('./rustup-install.sh', import.meta.url), 'utf8');
  assert.match(wrapper, /for attempt in 1 2 3/);
});

// The Apple gate must name all six values, so a partial set cannot pass for "dormant".
test('the macOS signing gate names all six Apple values and cleans up on every path', () => {
  const release = read('desktop-release.yml');
  const gate = release.slice(release.indexOf('- name: Decide how the app is signed'));
  const names = ['APPLE_CERTIFICATE', 'APPLE_CERTIFICATE_PASSWORD', 'APPLE_SIGNING_IDENTITY', 'APPLE_API_KEY', 'APPLE_API_ISSUER', 'APPLE_API_KEY_P8'];
  const loop = gate.match(/for name in ([A-Z_0-9 ]+); do/);
  assert.ok(loop, 'the gate loops over the secret names');
  assert.deepEqual(loop[1].split(' ').sort(), [...names].sort());
  assert.match(release, /- name: Remove the signing material\n\s+if: always\(\)/);
  assert.doesNotMatch(release, /rm -f "\$RUNNER_TEMP\/AuthKey\.p8"\n\s+else/, 'no cleanup only on the success path');
});

// Signing secrets belong to the protected environment: no job outside it reads them, and the
// release notes follow what the run did instead of a fixed claim.
test('release notes follow the signing result and secrets stay in the signing jobs', () => {
  const release = read('desktop-release.yml');
  assert.doesNotMatch(release, /The macOS app is not notarized: see the README for the first start\. The Windows programs have no Authenticode signature\."/);
  assert.match(release, /needs\.macos-app\.outputs\.notarized/);
  assert.match(release, /needs\.installer\.outputs\.signed/);
  const publish = release.slice(release.indexOf('\n  publish:'));
  assert.doesNotMatch(publish, /secrets\.(APPLE|WINDOWS)_/);
});

// signtool is not on PATH on hosted runners, and the portable ZIP holds its own build of the program.
test('Windows signing resolves signtool and signs the portable program too', () => {
  const release = read('desktop-release.yml');
  assert.doesNotMatch(release, /&\s*signtool\.exe/);
  assert.match(release, /name: Locate signtool/);
  assert.match(release, /signtool sign failed for the portable program|sign failed for the portable program/);
});

// The hardened-runtime entitlements are exactly the three device entitlements the policy documents.
test('the entitlements are the documented device entitlements and nothing else', () => {
  const plist = readFileSync(new URL('../experimental/app/entitlements.plist', import.meta.url), 'utf8');
  const keys = [...plist.matchAll(/<key>([^<]+)<\/key>/g)].map((m) => m[1]).sort();
  assert.deepEqual(keys, ['com.apple.security.device.audio-input', 'com.apple.security.device.camera']);
  const policy = readFileSync(new URL('../doc/code-signing-policy.md', import.meta.url), 'utf8');
  assert.match(policy, /microphone, camera, and audio input/);
});
