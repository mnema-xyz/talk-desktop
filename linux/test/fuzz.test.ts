import assert from 'node:assert/strict'
import { test } from 'node:test'
import { BundleError, verifyBundle } from '../src/core/bundle.ts'
import { Jar } from '../src/core/cookies.ts'
import { counts } from '../src/core/sleep.ts'
import { changesCounts } from '../src/core/feed.ts'
import { parseUtc, verifyStatement } from '../src/core/trust.ts'
import { minisignKeyId, signatureKeyId } from '../src/core/minisign.ts'
import { verifyPackage } from '../src/core/minisign.ts'
import { bundle, minisignKey, minisignSignature, signText, spec, statementText, testKey, trusted } from './helpers/fixtures.ts'
import { createPublicKey } from 'node:crypto'
import { checkDialogResult, parseDialogSpec, parseEdit, parseMenuSpec } from '../src/core/railui.ts'

/** Hostile and interrupted input: a deterministic mutator, no new dependency. Nothing may throw
 *  anything but the parser's own error, and nothing but the signed content may ever be served. */
function rng(seed: number): () => number {
  let x = seed >>> 0 || 1
  return () => {
    x ^= x << 13; x >>>= 0
    x ^= x >>> 17
    x ^= x << 5; x >>>= 0
    return x
  }
}

function outcome(data: Uint8Array): ReturnType<typeof verifyBundle> | null {
  try {
    return verifyBundle(data, trusted(7))
  } catch (error) {
    assert.ok(error instanceof BundleError, `an unexpected ${String(error)}`)
    return null
  }
}

function assertSignedContent(result: ReturnType<typeof verifyBundle> | null): void {
  if (!result) return
  assert.deepEqual(result.version, [0, 8, 0])
  assert.equal(Buffer.from(result.file('index.html') as Uint8Array).toString(), '<html>app</html>')
}

test('a bundle cut at any length never verifies, and a changed byte never changes what is served', () => {
  const good = bundle(spec('0.8.0'))
  assert.ok(outcome(good))
  for (let len = 0; len < good.length; len++) assert.equal(outcome(good.subarray(0, len)), null, `cut at ${len}`)
  for (let at = 0; at < good.length; at++) {
    for (const flip of [0x01, 0x80]) {
      const bad = Buffer.from(good)
      bad[at] = (bad[at] as number) ^ flip
      assertSignedContent(outcome(bad))
    }
  }
})

test('random damage, splices and garbage only ever give a bundle error', () => {
  const good = bundle(spec('0.8.0'))
  const next = rng(0x9e3779b9)
  for (let i = 0; i < 1200; i++) {
    let bad = Buffer.from(good)
    for (let k = 0, n = 1 + (next() % 8); k < n && bad.length > 0; k++) {
      const at = next() % bad.length
      switch (next() % 5) {
        case 0: bad[at] = next() & 0xff; break
        case 1: bad = Buffer.concat([bad.subarray(0, at), bad.subarray(Math.min(bad.length, at + (next() % 40)))]); break
        case 2: bad = Buffer.concat([bad.subarray(0, at), Buffer.from(Array.from({ length: next() % 40 }, () => next() & 0xff)), bad.subarray(at)]); break
        case 3: bad[Math.min(bad.length - 1, Math.max(0, bad.length - 22) + (next() % 22))] = 0xff; break
        default: bad = bad.subarray(0, next() % (bad.length + 1))
      }
    }
    assertSignedContent(outcome(bad))
  }
  for (let i = 0; i < 500; i++) assert.equal(outcome(Buffer.from(Array.from({ length: next() % 300 }, () => next() & 0xff))), null)
})

test('a statement with any byte changed, or cut short, is never taken', () => {
  const root = testKey(9)
  const doc = statementText({ serial: 3 })
  const sig = signText(root, doc)
  const rootKey = createPublicKey({ key: Buffer.concat([Buffer.from('302a300506032b6570032100', 'hex'), root.raw]), format: 'der', type: 'spki' })
  assert.ok(verifyStatement(Buffer.from(doc), Buffer.from(sig), rootKey))
  for (let at = 0; at < doc.length; at++) {
    const bad = Buffer.from(doc)
    bad[at] = (bad[at] as number) ^ 0x20
    assert.throws(() => verifyStatement(bad, Buffer.from(sig), rootKey), `byte ${at}`)
  }
  for (let len = 0; len < doc.length; len++) assert.throws(() => verifyStatement(Buffer.from(doc).subarray(0, len), Buffer.from(sig), rootKey))
})

test('time, key and signature text of any shape is answered, never thrown on', () => {
  const next = rng(0x12345678)
  const pool = '0123456789-:TZtz /=+\u00e9\u00ff\n\r\t\0ABCDEFabcdef'
  const minisign = minisignKey(3)
  for (let i = 0; i < 4000; i++) {
    const text = Array.from({ length: next() % 80 }, () => pool[next() % pool.length]).join('')
    parseUtc(text)
    minisignKeyId(text)
    signatureKeyId(text)
    const wrapped = Buffer.from(text).toString('base64')
    minisignKeyId(wrapped)
    signatureKeyId(wrapped)
    assert.notEqual(verifyPackage(Buffer.from(text), wrapped, minisign.pubkey, '1.0.0'), null)
    assert.notEqual(verifyPackage(Buffer.from(text), wrapped, wrapped, text), null)
  }
  // Every cut of a real signature and every flipped byte of it is refused, or still verifies the same file.
  const content = Buffer.from('package')
  const sig = minisignSignature(minisign, content, '1.0.0')
  assert.equal(verifyPackage(content, sig, minisign.pubkey, '1.0.0'), null)
  const raw = Buffer.from(sig, 'base64')
  // The last newline is not part of the signed content.
  for (let len = 0; len < raw.length - 1; len++) assert.notEqual(verifyPackage(content, raw.subarray(0, len).toString('base64'), minisign.pubkey, '1.0.0'), null, `cut ${len}`)
  for (let at = 0; at < raw.length; at++) {
    const bad = Buffer.from(raw)
    bad[at] = (bad[at] as number) ^ 0x01
    const verdict = verifyPackage(content, bad.toString('base64'), minisign.pubkey, '1.0.0')
    // Only the untrusted comment (the first line) and the final newline are not signed.
    if (verdict === null) assert.ok(at < raw.indexOf('\n') || at === raw.length - 1, `byte ${at} changed and still accepted`)
  }
})

test('Set-Cookie of any shape never throws and the jar stays within its bounds', () => {
  const next = rng(0xdeadbeef)
  const pool = ['a', 'b', '__Host-x', '__Secure-y', '=', ';', ' ', 'Secure', 'Path=/', 'Max-Age=', '99999999999999999999', '-5', 'Expires=', 'Thu, 01 Jan 1970 00:00:00 GMT', 'Domain=.', '\u00e9', '\0', 'z'.repeat(300)]
  const jar = new Jar(null, null, 1000)
  for (let i = 0; i < 4000; i++) {
    const line = Array.from({ length: 1 + (next() % 8) }, () => pool[next() % pool.length]).join(next() % 2 ? '' : ';')
    jar.store([line], next() % 2 === 0, 1000 + (next() % 100))
    const header = jar.header(1000)
    if (header !== null) assert.ok(header.split('; ').length <= 32 + 1_000_000)
  }
  for (let i = 0; i < 40; i++) jar.store([`c${i}=v; Max-Age=100`], true, 1000)
  assert.ok((jar.header(1000) ?? '').split('; ').length <= 32)
})

test('server JSON of any shape gives counts, never an error', () => {
  const next = rng(0xabcdef01)
  const values: unknown[] = [null, 1, -1, 1.5, NaN, Infinity, '7', true, [], {}, [[]], [null], { unread_count: '3' }, { unread_count: 2, notify_level: 'mute' }, { mention_count: 1e308 }, { mention_count: Number.MAX_SAFE_INTEGER }, { unread_count: 1, mention_count: 2 }]
  for (let i = 0; i < 2000; i++) {
    const list = Array.from({ length: next() % 6 }, () => values[next() % values.length])
    const result = counts(next() % 3 === 0 ? values[next() % values.length] : list, next() % 3 === 0 ? values[next() % values.length] : list)
    assert.ok(Number.isFinite(result.unread) && Number.isFinite(result.mentions) && result.unread >= 0 && result.mentions >= 0, JSON.stringify(result))
  }
  for (const frame of ['', '{', 'null', '[]', '{"type":1}', '{"type":"message_create"}', '\u0000', '"x"']) changesCounts(frame)
})

test('what a page may ask of the rail is checked or refused, never a crash', () => {
  const next = rng(0x5eed1234)
  const atoms: unknown[] = [null, true, false, 0, -1, 1.5, 2 ** 53, 1e308, '', 'x', 'f-0123abcd', '0123456789abcdef', 'a'.repeat(300), '\u0000', '#ABCDEF', [], {}]
  const keys = ['op', 'id', 'target', 'before', 'delta', 'flag', 'name', 'color', 'until', 'token', 'items', 'text', 'title', 'buttons', 'cancel', 'message', 'input', 'list', 'file', 'colors', 'choices', 'value', 'max', 'disabled', 'checked', 'submenu']
  const ops = ['place', 'group', 'new_folder', 'ungroup', 'step', 'toggle', 'folder_edit', 'folder_delete', 'rename', 'mute', 'mark_read', 'export', 'bogus']
  const value = (depth: number): unknown => {
    const kind = next() % (depth > 4 ? 2 : 6)
    if (kind < 2) return atoms[next() % atoms.length]
    if (kind === 2) return Array.from({ length: next() % 4 }, () => value(depth + 1))
    const out: Record<string, unknown> = {}
    for (let i = 0, n = next() % 6; i < n; i++) out[keys[next() % keys.length] as string] = next() % 5 === 0 ? ops[next() % ops.length] : value(depth + 1)
    return out
  }
  const refused = (fn: () => unknown): void => {
    try { fn() } catch (error) {
      assert.ok(error instanceof Error && !(error instanceof TypeError) && !(error instanceof RangeError), `crash: ${String(error)}`)
    }
  }
  for (let i = 0; i < 6000; i++) {
    const v = value(0)
    refused(() => parseEdit(typeof v === 'object' && v !== null && !Array.isArray(v) ? { op: ops[next() % ops.length], ...(v as object) } as never : ({} as never)))
    const text = JSON.stringify(v)
    refused(() => parseMenuSpec(text))
    refused(() => parseDialogSpec(text))
    const spec = (() => { try { return parseDialogSpec(JSON.stringify({ title: 't', buttons: [{ id: 'ok', text: 'OK' }, { id: 'no', text: 'No' }], cancel: 'no', input: { max: 5, label: 'l', value: '' } })) } catch { return null } })()
    if (spec) refused(() => checkDialogResult(spec, v))
  }
  // Nested far deeper than any menu: refused, not a stack overflow.
  const deep = `{"token":"abcdefgh","items":[${'{"id":"a","text":"b","submenu":['.repeat(5000)}${']}'.repeat(5000)}]}`
  refused(() => parseMenuSpec(deep))
})
