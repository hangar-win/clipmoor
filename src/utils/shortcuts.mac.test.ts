import { expect, test, vi } from 'vitest'

vi.mock('@/lib/platform', () => ({ isMac: true }))

const { DEFAULT_SHORTCUTS, chordFromKey, formatChord, formatQuick } = await import('./shortcuts')

const k = (keyCode: number, mods: Partial<{ ctrlKey: boolean; shiftKey: boolean; altKey: boolean; metaKey: boolean }> = {}) => ({ keyCode, ctrlKey: false, shiftKey: false, altKey: false, metaKey: false, ...mods })

test('mac opens with command shift V and shows modifiers as symbols in mac order', () => {
  expect(formatChord(DEFAULT_SHORTCUTS.open)).toBe('⇧⌘V')
  expect(formatChord({ ctrl: true, shift: true, alt: true, win: true, key: 0x0d })).toBe('⌃⌥⇧⌘Enter')
  expect(formatQuick(DEFAULT_SHORTCUTS.quick)).toBe('⌘1–9')
})

test('command records as the primary modifier and control as the secondary one', () => {
  expect(chordFromKey(k(0x56, { metaKey: true, shiftKey: true }))).toEqual({ ctrl: true, shift: true, alt: false, win: false, key: 0x56 })
  expect(chordFromKey(k(0x41, { ctrlKey: true }))).toEqual({ ctrl: false, shift: false, alt: false, win: true, key: 0x41 })
  expect(chordFromKey(k(93, { metaKey: true }))).toBeNull()
})
