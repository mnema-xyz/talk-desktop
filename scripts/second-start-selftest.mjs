// Starts the real macOS app a second time, from another place and under another file
// name, while the first copy is running, frozen, killed, and beside seven others. A
// second start brings the running copy up, or says that it does not answer; it never
// ends in silence and never ends the other copy. Windows has a check of its own
// (test-windows-second-start.ps1), Linux an end-to-end test (linux/test/e2e/second.e2e.ts).
//
//   node scripts/second-start-selftest.mjs <path to the host executable>
import { execFileSync, spawn, spawnSync } from 'node:child_process'
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

const exe = process.argv[2]
if (!exe || !existsSync(exe)) throw new Error('usage: second-start-selftest.mjs <host executable>')
if (process.platform !== 'darwin') throw new Error('this check is for macOS')
// The app shares its identifier with an installed copy, which would be asked for its window too.
if (!process.env.CI) throw new Error('this check starts the real app; run it on a disposable machine (CI)')

const config = JSON.parse(readFileSync(new URL('../experimental/app/tauri.conf.json', import.meta.url), 'utf8'))
const dir = mkdtempSync(join(tmpdir(), 'mnema-second-'))
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
// After the wait for the folder (1.5 s) the running copy has 3 s; the rest is for a slow machine.
const LIMIT = 15_000
// The message in English, the language of the machines this runs on.
const DIALOG = 'already running but does not respond. Wait a moment and try again. If that does not help, end it in Activity Monitor and start it again.'

/** An app bundle around the program, as the disk image brings it. */
function bundle(name) {
  const contents = join(dir, `${name}.app`, 'Contents')
  mkdirSync(join(contents, 'MacOS'), { recursive: true })
  copyFileSync(exe, join(contents, 'MacOS', 'app'))
  const entries = { CFBundleIdentifier: config.identifier, CFBundleName: name, CFBundleExecutable: 'app', CFBundlePackageType: 'APPL' }
  const keys = Object.entries(entries).map(([key, value]) => `<key>${key}</key><string>${value}</string>`).join('')
  writeFileSync(join(contents, 'Info.plist'), `<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict>${keys}</dict></plist>`)
  execFileSync('/usr/bin/codesign', ['--force', '--sign', '-', join(dir, `${name}.app`)])
  return join(contents, 'MacOS', 'app')
}

const children = []
function start(program) {
  const env = { ...process.env, HOME: join(dir, 'home'), MNEMA_DEBUG_PROTOCOL: '1', MNEMA_DESKTOP_NO_UPDATE_CHECK: '1' }
  const child = spawn(program, [], { env, stdio: ['ignore', 'pipe', 'pipe'] })
  const copy = { child, output: '', begin: Date.now(), code: undefined, ms: 0 }
  for (const stream of [child.stdout, child.stderr]) stream.on('data', (data) => { copy.output += data })
  child.on('exit', (code, signal) => { copy.code = code ?? signal; copy.ms = Date.now() - copy.begin })
  children.push(copy)
  return copy
}
async function until(check, ms, what) {
  const deadline = Date.now() + ms
  while (!check()) {
    if (Date.now() > deadline) throw new Error(`${what}\n${children.map((c) => `[${c.child.pid}, ${c.code}] ${c.output.slice(-500)}`).join('\n')}`)
    await sleep(50)
  }
}
/** The app shows its first page. */
const serves = (copy) => until(() => { if (copy.code !== undefined) throw new Error(`the app ended with ${copy.code}: ${copy.output}`); return copy.output.includes('mnema://localhost/ -> 200') }, 90_000, 'the app served no page')
const dialogs = () => spawnSync('/usr/bin/pgrep', ['-f', DIALOG], { encoding: 'utf8' }).stdout.split('\n').filter(Boolean)
const closeDialogs = () => spawnSync('/usr/bin/pkill', ['-f', DIALOG])

/** Which app is in front: told, not required, since a machine without a person may keep another one there. */
function front(pid) {
  const app = spawnSync('/usr/bin/lsappinfo', ['front'], { encoding: 'utf8' }).stdout.trim()
  const info = spawnSync('/usr/bin/lsappinfo', ['info', '-only', 'pid', app], { encoding: 'utf8' }).stdout
  return Number(/=\s*(\d+)/.exec(info)?.[1]) === pid ? 'in front' : 'not in front'
}

async function second(program, what, code) {
  const copy = start(program)
  await until(() => copy.code !== undefined, LIMIT, `${what}: the second start did not end`)
  if (copy.code !== code) throw new Error(`${what}: ended with ${copy.code}, expected ${code}: ${copy.output}`)
  const shown = dialogs().length
  if (shown !== (code === 0 ? 0 : 1)) throw new Error(`${what}: ${shown} messages`)
  closeDialogs()
  console.log(`ok   ${what} (ended after ${copy.ms} ms with ${code}, ${shown} message)`)
}

try {
  mkdirSync(join(dir, 'home'))
  const [old, fresh] = [bundle('Mnema Desktop DEV'), bundle('Mnema Desktop')]
  const first = start(old)
  await serves(first)
  await second(fresh, 'a second start hands over to a running copy under an older name', 0)
  await sleep(500)
  console.log(`     the running copy is ${front(first.child.pid)}`)
  // A copy counts as starting for its first 30 s.
  await until(() => Date.now() - first.begin > 32_000, 60_000, 'waiting')
  first.child.kill('SIGSTOP')
  await second(fresh, 'a frozen copy is named', 1)
  first.child.kill('SIGCONT')
  await second(fresh, 'the copy goes on, so nobody ended it', 0)
  // The advice of the message: end it, start again.
  first.child.kill('SIGKILL')
  await until(() => first.code !== undefined, 5000, 'the first copy did not end')
  const next = start(fresh)
  await serves(next)
  console.log('ok   after the frozen copy was ended the app starts')
  next.child.kill('SIGKILL')
  await until(() => next.code !== undefined, 5000, 'the copy did not end')
  const eight = Array.from({ length: 8 }, (_, i) => start(i % 2 ? old : fresh))
  const left = () => eight.filter((copy) => copy.code === undefined)
  await until(() => left().length <= 1, 40_000, 'more than one of eight starts at once is left')
  if (left().length !== 1) throw new Error('none of eight starts at once runs')
  await serves(left()[0])
  if (dialogs().length !== 0) throw new Error('a start beside seven others called the app stuck')
  console.log(`ok   of eight starts at once one runs (the others: ${eight.filter((c) => c.code !== undefined).map((c) => c.code).join(' ')})`)
} finally {
  for (const { child } of children) child.kill('SIGKILL')
  closeDialogs()
  await sleep(300)
  rmSync(dir, { recursive: true, force: true })
}
console.log('second start self-test passed')
