/**
 * What the host accepts for an OS notification. The text comes from a server
 * the user chose, so it is shown as plain text only, bounded, and never
 * trusted: control characters are flattened, ids must be plain identifiers and
 * toasts are rate limited. Pure, so it is tested without Electron.
 */
export const MAX_TITLE = 100
export const MAX_BODY = 240
const MAX_ID = 64
/** What the launcher badge and the rail show at most. */
export const MAX_BADGE = 999
/** Shortest gap between two toasts. */
export const MIN_GAP_MS = 300

/**
 * The invisible format characters that are dropped from text a server controls:
 * soft hyphen, bidi marks, overrides and isolates, zero-width spaces, the word
 * joiner, the byte order mark and the tag characters. The same set as
 * `is_invisible` in the Tauri host (`web_notify`); the zero-width joiner and
 * non-joiner stay.
 */
export const INVISIBLE = /[\u00AD\u061C\u180E\u200B\u200E\u200F\u202A-\u202E\u2060-\u2064\u2066-\u206F\uFEFF\u{E0000}-\u{E007F}]/gu

export function cleanText(text: string, max: number): string {
  const flat = text.replace(INVISIBLE, '').replace(/\p{Cc}/gu, ' ').split(/\s+/u).filter((part) => part !== '').join(' ')
  const chars = Array.from(flat)
  if (chars.length <= max) return flat
  return `${chars.slice(0, Math.max(0, max - 1)).join('')}…`
}

/**
 * libnotify renders the body as markup (`<a href>`, `<b>`, `&amp;`) on the
 * daemons that support it, and Electron passes the text through unescaped. The
 * three markup characters become look-alikes, one for one, so the text keeps
 * its length and reads the same but can never form a tag or an entity.
 */
export function neutraliseMarkup(text: string): string {
  return text.replace(/&/g, '\uFF06').replace(/</g, '\u2039').replace(/>/g, '\u203A')
}

/** Server-controlled toast text for the Linux notification service: cleaned, bounded and free of markup. */
export function toastText(text: string, max: number): string {
  return neutraliseMarkup(cleanText(text, max))
}

export function validId(id: string): boolean {
  return id.length > 0 && id.length <= MAX_ID && /^[A-Za-z0-9-]+$/.test(id)
}

/** A count as the badge and the rail show it: a whole number from 0 to MAX_BADGE. */
export function badgeCount(count: number): number {
  return Number.isFinite(count) ? Math.min(MAX_BADGE, Math.max(0, Math.trunc(count))) : 0
}

export const MAX_SERVER_NAME = 60

/** The title with the name of the server behind it, once there is more than one: a toast says which server it is from. */
export function taggedTitle(title: string, name: string, several: boolean): string {
  const clean = toastText(title, MAX_TITLE)
  return several ? `${clean} \u00b7 ${toastText(name, MAX_SERVER_NAME)}` : clean
}

/** What the throttle says about a toast: show it now, or keep it (`flush`: this one starts the wait, whoever holds the newest one at the end shows it). */
export type ToastOffer<T> = { kind: 'show', toast: T } | { kind: 'held', waitMs: number, flush: boolean }

/**
 * One throttle per server (a server that floods does not hold up the others):
 * a toast inside `MIN_GAP_MS` of the last one is kept, the newest kept toast
 * replaces an older one, and it is shown when the gap is over. Nothing is
 * lost but the toasts in between (as in the Tauri host's `throttle.rs`).
 */
export class ToastGates<T = unknown> {
  private readonly last = new Map<string, number>()
  private readonly held = new Map<string, T>()

  offer(server: string, now: number, toast: T): ToastOffer<T> {
    const at = this.last.get(server)
    if (at !== undefined && now - at < MIN_GAP_MS) {
      const flush = !this.held.has(server)
      this.held.set(server, toast)
      return { kind: 'held', waitMs: MIN_GAP_MS - (now - at), flush }
    }
    this.held.delete(server)
    this.last.set(server, now)
    return { kind: 'show', toast }
  }

  /** The kept toast, when its wait is over; it starts a new gap. */
  takeHeld(server: string, now: number): T | null {
    const toast = this.held.get(server)
    if (toast === undefined) return null
    this.held.delete(server)
    this.last.set(server, now)
    return toast
  }

  /** A toast that could not be shown does not use up the gap. */
  release(server: string): void {
    this.last.delete(server)
  }

  forget(server: string): void {
    this.last.delete(server)
    this.held.delete(server)
  }
}

/** What a menu entry of the Servers menu does. */
export type ServerMenuAction = { kind: 'nth', number: number } | { kind: 'add' } | { kind: 'switch' }

export function serverMenuAction(id: string): ServerMenuAction | null {
  if (id === 'server-add') return { kind: 'add' }
  if (id === 'server-switch') return { kind: 'switch' }
  const match = /^server-([1-9])$/.exec(id)
  return match ? { kind: 'nth', number: Number(match[1]) } : null
}
