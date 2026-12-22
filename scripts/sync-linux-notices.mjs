#!/usr/bin/env node
// Rewrites the Electron and ws version rows of linux/THIRD_PARTY_NOTICES.md from
// linux/package.json, so a dependency bump needs no hand edit. `--check` only
// verifies. Part of scripts/regen-generated.sh.
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

export function syncNotices(notices, pkg) {
  const row = (name, version) => {
    const pattern = new RegExp(`^(\\| \\[${name}\\]\\([^)]*\\) \\| )[^ |]+( \\|)`, 'm');
    if (!pattern.test(notices)) throw new Error(`No ${name} row in THIRD_PARTY_NOTICES.md.`);
    notices = notices.replace(pattern, `$1${version}$2`);
  };
  row('Electron', pkg.devDependencies.electron);
  row('ws', pkg.dependencies.ws);
  return notices;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const linux = join(dirname(fileURLToPath(import.meta.url)), '..', 'linux');
  const file = join(linux, 'THIRD_PARTY_NOTICES.md');
  const pkg = JSON.parse(readFileSync(join(linux, 'package.json'), 'utf8'));
  const current = readFileSync(file, 'utf8');
  const next = syncNotices(current, pkg);
  if (process.argv.includes('--check')) {
    if (next !== current) {
      process.stderr.write('linux/THIRD_PARTY_NOTICES.md is stale; run scripts/regen-generated.sh and commit the result.\n');
      process.exit(1);
    }
  } else if (next !== current) {
    writeFileSync(file, next);
    process.stdout.write('Updated linux/THIRD_PARTY_NOTICES.md.\n');
  }
}
