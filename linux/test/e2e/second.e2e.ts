/**
 * A second start on Linux, with real processes. The lock is Electron's own: a
 * running copy answers the second start and shows its window, and only then does
 * the second start end. A copy that does not answer is replaced after 20 s, so no
 * start ends in silence. The Tauri host has its own answer to this
 * (`experimental/app/src/second_start.rs`).
 *
 * Not checked here: many starts in the same moment. Electron's lock lets two of
 * them through now and then (eight at once: 2 of 10 rounds on a busy machine; two
 * starts up to 300 ms apart: none of 40).
 */
import assert from 'node:assert/strict'
import { once } from 'node:events'
import { rmSync } from 'node:fs'
import { test } from 'node:test'
import { type Running, launch } from './launch.ts'

/** Ends a copy that may have been killed already, and removes the folder it used. */
async function end(app: Running | null | undefined, dataDir: string): Promise<void> {
  if (app && app.child.exitCode === null && app.child.signalCode === null) await app.stop()
  rmSync(dataDir, { recursive: true, force: true })
}

/** A start on the folder of another copy: the app once it shows its rail, or the code it ended with. */
async function again(dataDir: string): Promise<{ app: Running | null, code: number | null, ms: number }> {
  const begin = Date.now()
  // The debugging port is there before the lock is asked, so a port alone does not mean that the app runs.
  const app = await launch({ MNEMA_DESKTOP_DATA_DIR: dataDir })
  const ended = app.child.exitCode === null ? once(app.child, 'exit').then(() => false) : Promise.resolve(false)
  const runs = await Promise.race([ended, app.role('rail', 40_000).then(() => true, () => ended)])
  return { app: runs ? app : null, code: app.child.exitCode, ms: Date.now() - begin }
}

test('a second start hands over to the running copy and ends well', async () => {
  const first = await launch()
  try {
    await first.role('rail')
    const second = await again(first.dataDir)
    assert.equal(second.app, null)
    assert.equal(second.code, 0)
    assert.ok(second.ms < 15_000, `${second.ms} ms`)
    assert.equal(first.child.exitCode, null)
  } finally { await end(first, first.dataDir) }
})

test('after a killed copy the next start runs', async () => {
  const first = await launch()
  await first.role('rail')
  const gone = once(first.child, 'exit')
  first.child.kill('SIGKILL')
  await gone
  const second = await again(first.dataDir)
  try { assert.ok(second.app, `ended with ${second.code}`) } finally { await end(second.app, first.dataDir) }
})

test('a frozen copy does not keep the next start from running', async () => {
  const first = await launch()
  await first.role('rail')
  first.child.kill('SIGSTOP')
  const second = await again(first.dataDir)
  try {
    assert.ok(second.app, `ended with ${second.code}`)
    assert.ok(second.ms < 40_000, `${second.ms} ms`)
  } finally {
    first.child.kill('SIGCONT')
    await end(second.app, first.dataDir)
    await end(first, first.dataDir)
  }
})
