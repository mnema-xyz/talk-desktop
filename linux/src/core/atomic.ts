import { closeSync, fsyncSync, mkdirSync, openSync, renameSync, rmSync, writeSync } from 'node:fs'
import { dirname } from 'node:path'

export interface AtomicOptions {
  /** File mode, 0600 by default: everything written here is private to the user. */
  mode?: number
  /** Create the parent directory with this mode when given. */
  dirMode?: number
  /** Flush the file to disk before the rename. */
  sync?: boolean
}

/**
 * Writes next to the target and renames over it, so a reader sees the old file
 * or the whole new one. The temporary file is removed again when the write
 * fails (a full disk must not leave a half-written package behind); the error
 * is passed on.
 */
/** Writes every byte: a single `writeSync` may write fewer than asked, and no progress is an error. */
export function writeAll(fd: number, bytes: Uint8Array, write: (fd: number, chunk: Uint8Array) => number = writeSync): void {
  let done = 0
  while (done < bytes.length) {
    const n = write(fd, bytes.subarray(done))
    if (!Number.isInteger(n) || n <= 0) throw new Error('short write')
    done += n
  }
}

/** Flushes the directory entry of a rename; a platform that cannot open a directory is left as it was. */
export function syncDirectory(dir: string): void {
  try {
    const fd = openSync(dir, 'r')
    try { fsyncSync(fd) } finally { closeSync(fd) }
  } catch { /* not supported here */ }
}

export function writeFileAtomic(path: string, bytes: Uint8Array, options: AtomicOptions = {}): void {
  if (options.dirMode !== undefined) mkdirSync(dirname(path), { recursive: true, mode: options.dirMode })
  const partial = `${path}.partial`
  try {
    const fd = openSync(partial, 'w', options.mode ?? 0o600)
    try {
      writeAll(fd, bytes)
      if (options.sync) fsyncSync(fd)
    } finally {
      closeSync(fd)
    }
    renameSync(partial, path)
    if (options.sync) syncDirectory(dirname(path))
  } catch (error) {
    rmSync(partial, { force: true })
    throw error
  }
}
