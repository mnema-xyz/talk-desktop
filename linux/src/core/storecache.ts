/**
 * What the store keeps on disk next to the cache: the recorded floors and marks,
 * and the verification of the cached bundle files.
 */
import { copyFileSync, existsSync, readFileSync, readdirSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { MAX_ZIP, type Bundle, type TrustedKey, BundleError, verifyBundle } from './bundle.ts'
import type { Held } from './store.ts'
import { type Version, compareVersions, parseVersion } from './version.ts'

const MAX_CACHED_FILES = 16
export const STATE_FILE = 'state.json'
const STATE_BACKUP = 'state.json.bak'

export interface PersistedState {
  /** Highest `security_floor` each signing key ever declared (key id). */
  floors: Record<string, string>
  /** Highest bundle version ever verified per `web_client_api` and signing key. */
  marks: Record<string, Record<string, string>>
  last_check: number
}

export function readVersions(raw: unknown): Map<string, Version> {
  const out = new Map<string, Version>()
  if (typeof raw === 'object' && raw !== null) {
    for (const [key, value] of Object.entries(raw)) {
      const v = typeof value === 'string' ? parseVersion(value) : null
      if (v) out.set(key, v)
    }
  }
  return out
}

export function verifyFile(path: string, keys: readonly TrustedKey[]): Bundle {
  let size: number
  try {
    size = statSync(path).size
  } catch {
    throw new BundleError('unreadable')
  }
  if (size > MAX_ZIP) throw new BundleError('unreadable')
  let bytes: Buffer
  try {
    bytes = readFileSync(path)
  } catch {
    throw new BundleError('unreadable')
  }
  return verifyBundle(bytes, keys)
}

export function cachedFiles(dir: string | null): string[] {
  if (!dir) return []
  let names: string[]
  try {
    names = readdirSync(dir)
  } catch {
    return []
  }
  const files = names
    .filter((name) => name.startsWith('mnema-web-') && name.endsWith('.zip'))
    .filter((name) => { try { return statSync(join(dir, name)).isFile() } catch { return false } })
    .sort()
  return files.slice(0, MAX_CACHED_FILES)
}

function parseState(path: string): Partial<PersistedState> | null {
  try {
    const parsed: unknown = JSON.parse(readFileSync(path, 'utf8'))
    return typeof parsed === 'object' && parsed !== null && !Array.isArray(parsed) ? (parsed as Partial<PersistedState>) : null
  } catch {
    return null
  }
}

/**
 * The recorded state. A file that is there but cannot be read falls back to the last good copy
 * (`state.json.bak`, as in the Tauri host), so a torn write does not drop the floors and marks.
 * A missing file is a fresh start: the marks are rebuilt from the held bundles.
 */
export function readState(dir: string | null): Partial<PersistedState> {
  if (!dir || !existsSync(join(dir, STATE_FILE))) return {}
  return parseState(join(dir, STATE_FILE)) ?? parseState(join(dir, STATE_BACKUP)) ?? {}
}

/** Keeps the file in place as the fallback while it is still whole. */
export function keepBackup(dir: string): void {
  const current = join(dir, STATE_FILE)
  if (parseState(current)) {
    try { copyFileSync(current, join(dir, STATE_BACKUP)) } catch { /* the backup is a convenience */ }
  }
}

/** The recorded marks per web client API; entries that are not a contract number are dropped. */
export function readMarks(raw: PersistedState['marks'] | undefined): Map<number, Map<string, Version>> {
  const marks = new Map<number, Map<string, Version>>()
  for (const [api, by] of Object.entries(raw ?? {})) {
    const n = Number(api)
    if (Number.isInteger(n) && n >= 1) marks.set(n, readVersions(by))
  }
  return marks
}

/**
 * Verifies the built-in bundle and every cached file. A bundle that fails
 * verification is named in `rejected`; a version held twice is kept once.
 */
export function verifyAll(dir: string | null, builtin: Uint8Array | null, keys: readonly TrustedKey[]): { verified: Held[], rejected: string[] } {
  const verified: Held[] = []
  const rejected: string[] = []
  if (builtin) {
    try {
      verified.push({ bundle: verifyBundle(builtin, keys), source: 'builtin' })
    } catch (error) {
      if (!(error instanceof BundleError)) throw error
      rejected.push('built-in')
    }
  }
  for (const name of cachedFiles(dir)) {
    try {
      const bundle = verifyFile(join(dir as string, name), keys)
      if (!verified.some((h) => compareVersions(h.bundle.version, bundle.version) === 0)) verified.push({ bundle, source: 'cache' })
    } catch (error) {
      if (!(error instanceof BundleError)) throw error
      rejected.push(name)
    }
  }
  return { verified, rejected }
}
