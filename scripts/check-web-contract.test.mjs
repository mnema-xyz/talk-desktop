import assert from 'node:assert/strict';
import { test } from 'node:test';
import { complaint, standIns, stated } from './check-web-contract.mjs';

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
