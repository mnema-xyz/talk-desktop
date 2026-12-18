/**
 * minisign verification of a downloaded package (the format of the Tauri
 * updater). The same rule as `verify_package` in
 * `experimental/app/src/native_updates.rs`: the package must verify against the
 * pinned public key, and the version recorded in the signed trusted comment
 * must equal the version the feed announced, so an old signed package cannot
 * be passed off under a newer version number.
 *
 * The signer also records the signed file's name (`file:`) in the trusted
 * comment. Given the feed key of this machine, the name must be the package
 * kind and architecture that key stands for, so a package signed for another
 * architecture or kind of the same version is refused even though its
 * signature is valid. A comment without a name (statements of the first
 * format) is not held to it; the installers check the bytes themselves.
 */
import { createHash } from 'node:crypto'
import { publicKeyFromRaw, verifyEd25519 } from './ed25519.ts'
import { strictBase64, strictUtf8 } from './encoding.ts'
import { compareVersions, parseVersion } from './version.ts'

export type VerifyError = 'key' | 'signature' | 'mismatch' | 'version' | 'target'

function text(wrapped: string): string | null {
  const raw = strictBase64(wrapped.trim())
  return raw ? strictUtf8(raw) : null
}

function lines(value: string): string[] {
  const out = value.split('\n').map((l) => l.replace(/\r$/, ''))
  if (out.at(-1) === '') out.pop()
  return out
}

interface MinisignKey { keyId: Buffer, raw: Buffer }
interface MinisignSignature { prehashed: boolean, keyId: Buffer, signature: Buffer, trustedComment: string, global: Buffer }

function decodeKey(value: string): MinisignKey | null {
  const bytes = strictBase64((lines(value)[1] ?? '').trim())
  if (!bytes || bytes.length !== 42 || bytes[0] !== 0x45 || bytes[1] !== 0x64) return null
  return { keyId: bytes.subarray(2, 10), raw: bytes.subarray(10) }
}

/** The signature line alone: algorithm `Ed` or `ED` (prehashed), key id, signature. */
function decodeSignatureLine(value: string): { bytes: Buffer, lines: string[] } | null {
  const all = lines(value)
  const bytes = strictBase64((all[1] ?? '').trim())
  if (!bytes || bytes.length !== 74 || bytes[0] !== 0x45 || (bytes[1] !== 0x64 && bytes[1] !== 0x44)) return null
  return { bytes, lines: all }
}

/** Key id (8 bytes, hex, file order) of a minisign public key in the form of `tauri.conf.json`: base64 of the `.pub` file. */
export function minisignKeyId(pubkey: string): string | null {
  const wrapped = text(pubkey)
  return wrapped === null ? null : (decodeKey(wrapped)?.keyId.toString('hex') ?? null)
}

/** Key id named by a minisign signature (base64 of the `.sig` file); the signature itself is not checked. */
export function signatureKeyId(signature: string): string | null {
  const wrapped = text(signature)
  return wrapped === null ? null : (decodeSignatureLine(wrapped)?.bytes.subarray(2, 10).toString('hex') ?? null)
}

function decodeSignature(value: string): MinisignSignature | null {
  const line = decodeSignatureLine(value)
  if (!line) return null
  const { bytes } = line
  const [, , trustedLine, globalLine] = line.lines
  if (!trustedLine?.startsWith('trusted comment: ')) return null
  const global = strictBase64((globalLine ?? '').trim())
  if (!global || global.length !== 64) return null
  return {
    prehashed: bytes[1] === 0x44,
    keyId: bytes.subarray(2, 10),
    signature: bytes.subarray(10),
    trustedComment: trustedLine.slice('trusted comment: '.length),
    global,
  }
}

const ARCH_NAMES: Record<string, RegExp> = {
  x86_64: /(?<![a-z0-9])(x86_64|x64|amd64)(?![a-z0-9])/,
  aarch64: /(?<![a-z0-9])(aarch64|arm64)(?![a-z0-9])/,
}

/** Whether a signed file name is the package a feed key (`linux-x86_64`, `linux-aarch64-deb`) asks for: its extension and its architecture. Keys of other platforms are not judged here. */
export function fileMatchesPlatform(file: string, platform: string): boolean {
  const m = /^linux-(x86_64|aarch64)(-deb)?$/.exec(platform)
  if (!m) return true
  if (!file.endsWith(m[2] ? '.deb' : '.AppImage')) return false
  const name = file.toLowerCase()
  const own = m[1] === 'x86_64' ? 'x86_64' : 'aarch64'
  const other = own === 'x86_64' ? 'aarch64' : 'x86_64'
  return (ARCH_NAMES[own] as RegExp).test(name) && !(ARCH_NAMES[other] as RegExp).test(name)
}

export function verifyPackage(bytes: Uint8Array, signature: string, pubkey: string, version: string, platform: string | null = null): VerifyError | null {
  const keyText = text(pubkey)
  const key = keyText === null ? null : decodeKey(keyText)
  const publicKey = key ? publicKeyFromRaw(key.raw) : null
  if (!key || !publicKey) return 'key'
  const sigText = text(signature)
  const sig = sigText === null ? null : decodeSignature(sigText)
  if (!sig) return 'signature'
  if (!key.keyId.equals(sig.keyId)) return 'mismatch'
  const message = sig.prehashed ? createHash('blake2b512').update(bytes).digest() : bytes
  if (!verifyEd25519(publicKey, message, sig.signature)) return 'mismatch'
  // Only after the package verified is the trusted comment covered by the signature.
  if (!verifyEd25519(publicKey, Buffer.concat([sig.signature, Buffer.from(sig.trustedComment)]), sig.global)) return 'mismatch'
  const signed = sig.trustedComment.split('\t').map((f) => (f.startsWith('version:') ? f.slice('version:'.length) : null)).find((f) => f !== null)
  const parsedSigned = signed === undefined || signed === null ? null : parseVersion(signed.replace(/^v+/, ''))
  const announced = parseVersion(version)
  if (!parsedSigned || !announced || compareVersions(parsedSigned, announced) !== 0) return 'version'
  if (platform !== null) {
    const file = sig.trustedComment.split('\t').find((f) => f.startsWith('file:'))?.slice('file:'.length)
    if (file !== undefined && !fileMatchesPlatform(file, platform)) return 'target'
  }
  return null
}
