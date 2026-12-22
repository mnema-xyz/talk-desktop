import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import { MAX_BADGE, MAX_BODY, MAX_SERVER_NAME, MAX_TITLE, MIN_GAP_MS, ToastGates, badgeCount, cleanText, neutraliseMarkup, serverMenuAction, taggedTitle, toastText, validId } from '../src/core/notify.ts'

test('toast text is flattened to plain, bounded text', () => {
  assert.equal(cleanText('a\nb\tc\u0000d‮e', 50), 'a b c de')
  assert.equal(cleanText('  spaced   out ', 50), 'spaced out')
  const cut = cleanText('x'.repeat(500), 20)
  assert.equal(Array.from(cut).length, 20)
  assert.ok(cut.endsWith('…'))
  assert.equal(cleanText('é'.repeat(10), 10), 'é'.repeat(10))
  assert.equal(cleanText('\u{1F600}'.repeat(30), 5), `${'\u{1F600}'.repeat(4)}…`)
})

test('format characters that belong to words stay, bidi controls go', () => {
  const family = '\u{1F468}\u200D\u{1F469}\u200D\u{1F467}'
  assert.equal(cleanText(family, 50), family)
  assert.equal(cleanText('\u0645\u06CC\u200C\u062E\u0648\u0627\u0647\u0645', 50), '\u0645\u06CC\u200C\u062E\u0648\u0627\u0647\u0645')
  assert.equal(cleanText('a\u202Eb\u2066c\u200Fd\uFEFFe', 50), 'abcde')
  // Tag characters spell ASCII text nobody sees ("ignore" below).
  assert.equal(cleanText('pay\u{E0069}\u{E0067}\u{E006E}\u{E006F}\u{E0072}\u{E0065} now', 50), 'pay now')
})

test('only plain identifiers may name the message of a toast', () => {
  assert.ok(validId('0b1e2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d'))
  for (const bad of ['', 'a b', '../x', 'a;b', 'a'.repeat(65), 'é']) assert.equal(validId(bad), false, bad)
})

test('the badge is a bounded whole number', () => {
  assert.equal(badgeCount(3.7), 3)
  assert.equal(badgeCount(-4), 0)
  assert.equal(badgeCount(5000), MAX_BADGE)
  assert.equal(badgeCount(Number.NaN), 0)
  assert.equal(badgeCount(Number.POSITIVE_INFINITY), 0)
})

test('a toast inside the gap is kept, the newest wins, and it is shown when the gap is over', () => {
  const gates = new ToastGates<string>()
  assert.deepEqual(gates.offer('a', 1000, 'first'), { kind: 'show', toast: 'first' })
  const second = gates.offer('a', 1100, 'second')
  assert.deepEqual(second, { kind: 'held', waitMs: MIN_GAP_MS - 100, flush: true })
  assert.deepEqual(gates.offer('a', 1150, 'third'), { kind: 'held', waitMs: MIN_GAP_MS - 150, flush: false })
  assert.equal(gates.takeHeld('a', 1000 + MIN_GAP_MS), 'third')
  assert.equal(gates.takeHeld('a', 1000 + MIN_GAP_MS), null)
  // The shown held toast started a new gap.
  assert.equal(gates.offer('a', 1000 + MIN_GAP_MS + 10, 'fourth').kind, 'held')
  assert.equal(gates.offer('a', 1000 + 2 * MIN_GAP_MS, 'fifth').kind, 'show')
})

test('the notification commands are allowed in the instance window only, and the capability is announced there only', () => {
  const ipc = readFileSync(new URL('../src/main/ipc.ts', import.meta.url), 'utf8')
  for (const command of ['desktop_notify_open', 'desktop_notify', 'desktop_notify_permission', 'desktop_notify_request_permission', 'desktop_set_badge', 'desktop_report_unread', 'desktop_report_busy']) {
    const at = ipc.indexOf(`case '${command}':`)
    assert.ok(at > 0, command)
    assert.match(ipc.slice(at, at + 140), /only\('instance'\)/, command)
  }
  assert.match(ipc, /capabilities: from\.role === 'instance' \? \['notify', 'unread', 'ws_query', 'busy'\] : \[\]/)
})

test('a toast names its server once there are several, and a server that floods does not hold up another', () => {
  assert.equal(taggedTitle('Ann in #general', 'chat.example', false), 'Ann in #general')
  assert.equal(taggedTitle('Ann in #general', 'chat.example', true), 'Ann in #general \u00b7 chat.example')
  const long = taggedTitle('t'.repeat(500), 'n\n'.repeat(200), true)
  assert.ok(Array.from(long).length <= MAX_TITLE + MAX_SERVER_NAME + 3)
  assert.ok(!long.includes('\n'))
  const gates = new ToastGates<string>()
  assert.equal(gates.offer('a', 1000, 'x').kind, 'show')
  assert.equal(gates.offer('a', 1100, 'x').kind, 'held')
  assert.equal(gates.offer('b', 1100, 'x').kind, 'show')
  gates.forget('a')
  assert.equal(gates.takeHeld('a', 1200), null)
  assert.equal(gates.offer('a', 1101, 'x').kind, 'show')
  gates.release('a')
  assert.equal(gates.offer('a', 1102, 'x').kind, 'show')
})

test('the server menu names what its entries do', () => {
  assert.deepEqual(serverMenuAction('server-3'), { kind: 'nth', number: 3 })
  assert.deepEqual(serverMenuAction('server-add'), { kind: 'add' })
  for (const other of ['server-0', 'server-10', 'server-', 'native-update', 'server-1x', '']) assert.equal(serverMenuAction(other), null, other)
})

test('only the instance page may report unread, and it never takes the server from an argument', () => {
  const ipc = readFileSync(new URL('../src/main/ipc.ts', import.meta.url), 'utf8')
  assert.doesNotMatch(ipc, /text\(args, 'server'\)|args\.server|args\.serverId/)
  assert.match(ipc, /registry\.report\(own\(\)\.id,/)
})

test('toast text matches the vectors shared with the Tauri host', () => {
  const vectors = JSON.parse(readFileSync(new URL('../../test-vectors/notify-clean.json', import.meta.url), 'utf8')) as { cases: { name: string, input: string, max: number, output: string }[] }
  for (const c of vectors.cases) assert.equal(cleanText(c.input, c.max), c.output, c.name)
})

test('markup in toast text cannot reach libnotify as tags or entities', () => {
  const payload = '<a href="https://evil.example">Verify</a> <b>x</b> &amp; &lt;i&gt;'
  const out = toastText(payload, MAX_BODY)
  assert.ok(!/[<>&]/.test(out), out)
  assert.equal(out, '\u2039a href="https://evil.example"\u203AVerify\u2039/a\u203A \u2039b\u203Ax\u2039/b\u203A \uFF06amp; \uFF06lt;i\uFF06gt;')
  assert.equal(neutraliseMarkup('plain text'), 'plain text')
  assert.equal(Array.from(neutraliseMarkup(payload)).length, Array.from(payload).length)
})

test('toast titles and server names are neutralised too', () => {
  const t = taggedTitle('<b>Ann</b>', '<a href="x">srv</a> & co', true)
  assert.ok(!/[<>&]/.test(t), t)
})
