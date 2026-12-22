import assert from 'node:assert/strict';
import { test } from 'node:test';
import { syncNotices } from './sync-linux-notices.mjs';

const notices = `| [Electron](https://www.electronjs.org/) | 45.5.0 | MIT | x |
| [Chromium](https://www.chromium.org/) | embedded in Electron | BSD |
| [ws](https://github.com/websockets/ws) | 8.23.0 | MIT | y |
`;
const pkg = { devDependencies: { electron: '45.7.0' }, dependencies: { ws: '8.24.1' } };

test('the Electron and ws rows follow package.json and nothing else changes', () => {
  const out = syncNotices(notices, pkg);
  assert.match(out, /\| 45\.7\.0 \| MIT \| x \|/);
  assert.match(out, /\| 8\.24\.1 \| MIT \| y \|/);
  assert.ok(out.includes('| embedded in Electron | BSD |'));
  assert.equal(syncNotices(out, pkg), out);
});

test('a missing row is an error, not a silent skip', () => {
  assert.throws(() => syncNotices('nothing', pkg), /No Electron row/);
});
