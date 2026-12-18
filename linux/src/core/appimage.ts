import { chmodSync, existsSync, renameSync, rmSync, writeFileSync } from 'node:fs'

/**
 * Replaces the running AppImage with a verified package: the new file is
 * written next to it and renamed over it, so a failure leaves the installed
 * program untouched. A running AppImage keeps working after the rename (its
 * inode stays mapped until it exits).
 */
/** ELF `e_machine` of the architectures the client ships for. */
const MACHINE: Record<string, number> = { x64: 0x3e, arm64: 0xb7 }

/** Whether the bytes are a 64-bit little-endian ELF built for this machine's architecture. */
export function isElfFor(bytes: Uint8Array, arch: string = process.arch): boolean {
  if (bytes.length < 20 || bytes[0] !== 0x7f || bytes[1] !== 0x45 || bytes[2] !== 0x4c || bytes[3] !== 0x46) return false
  const machine = MACHINE[arch]
  // EI_CLASS 2 (64-bit), EI_DATA 1 (little endian); e_machine is a 16-bit field at offset 18.
  return machine !== undefined && bytes[4] === 2 && bytes[5] === 1 && (bytes[18] ?? 0) + ((bytes[19] ?? 0) << 8) === machine
}

export function replaceAppImage(target: string, bytes: Uint8Array, arch: string = process.arch): void {
  if (!isElfFor(bytes, arch)) throw new Error('not an executable for this machine')
  if (!existsSync(target)) throw new Error('the AppImage is not where it was started from')
  const fresh = `${target}.new`
  try {
    writeFileSync(fresh, bytes, { mode: 0o755 })
    chmodSync(fresh, 0o755)
    renameSync(fresh, target)
  } catch (error) {
    rmSync(fresh, { force: true })
    throw error
  }
}
