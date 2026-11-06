import { describe, expect, it } from 'vitest'
import type { ActiveView } from '../api/types'
import {
  decideCoverModeKey,
  isTextEntryTarget,
  NOW_PLAYING_MODE_KEY,
  readNowPlayingMode,
  UiPrefsStore,
  type CoverKeyInput,
  type NowPlayingMode,
  type PrefsStorage,
} from '../stores/ui-prefs.svelte'

class MemoryStorage implements PrefsStorage {
  values = new Map<string, string>()
  getItem(key: string): string | null {
    return this.values.get(key) ?? null
  }
  setItem(key: string, value: string): void {
    this.values.set(key, value)
  }
}

const throwingStorage: PrefsStorage = {
  getItem: () => {
    throw new Error('blocked')
  },
  setItem: () => {
    throw new Error('blocked')
  },
}

describe('now playing mode preference', () => {
  it('reads a stored cover choice and falls back to console for anything else', () => {
    const storage = new MemoryStorage()
    expect(readNowPlayingMode(storage)).toBe('console')
    storage.setItem(NOW_PLAYING_MODE_KEY, 'cover')
    expect(readNowPlayingMode(storage)).toBe('cover')
    storage.setItem(NOW_PLAYING_MODE_KEY, 'fullscreen')
    expect(readNowPlayingMode(storage)).toBe('console')
    expect(readNowPlayingMode(null)).toBe('console')
  })

  it('persists changes and restores them in a new store instance', () => {
    const storage = new MemoryStorage()
    const first = new UiPrefsStore(storage)
    expect(first.nowPlayingMode).toBe('console')
    first.setNowPlayingMode('cover')
    expect(storage.getItem(NOW_PLAYING_MODE_KEY)).toBe('cover')
    expect(new UiPrefsStore(storage).nowPlayingMode).toBe('cover')
    first.setNowPlayingMode('console')
    expect(new UiPrefsStore(storage).nowPlayingMode).toBe('console')
  })

  it('keeps working in memory when storage throws', () => {
    const store = new UiPrefsStore(throwingStorage)
    expect(store.nowPlayingMode).toBe('console')
    expect(() => store.setNowPlayingMode('cover')).not.toThrow()
    expect(store.nowPlayingMode).toBe('cover')
  })
})

describe('C key decision', () => {
  const base: CoverKeyInput = {
    key: 'c',
    ctrlKey: false,
    altKey: false,
    metaKey: false,
    textEntryFocused: false,
    dialogOpen: false,
    activeView: 'tracks',
    mode: 'console',
  }
  const views: ActiveView[] = ['tracks', 'albums', 'album_detail', 'artists', 'playlists', 'now_playing', 'settings']
  const modes: NowPlayingMode[] = ['console', 'cover']

  it('leaves cover mode only from the cover view and opens cover everywhere else', () => {
    for (const activeView of views) {
      for (const mode of modes) {
        const expected = activeView === 'now_playing' && mode === 'cover' ? 'to_console' : 'open_cover'
        expect(decideCoverModeKey({ ...base, activeView, mode })).toBe(expected)
        expect(decideCoverModeKey({ ...base, key: 'C', activeView, mode })).toBe(expected)
      }
    }
  })

  it('ignores modifiers, other keys and focused text entry', () => {
    expect(decideCoverModeKey({ ...base, ctrlKey: true })).toBe('none')
    expect(decideCoverModeKey({ ...base, altKey: true })).toBe('none')
    expect(decideCoverModeKey({ ...base, metaKey: true })).toBe('none')
    expect(decideCoverModeKey({ ...base, key: 'v' })).toBe('none')
    expect(decideCoverModeKey({ ...base, textEntryFocused: true })).toBe('none')
    expect(decideCoverModeKey({ ...base, dialogOpen: true })).toBe('none')
  })

  it('treats text fields as text entry but not buttons, sliders or the cover frame', () => {
    const el = (tagName: string, type = '', isContentEditable = false) => ({ tagName, type, isContentEditable })
    expect(isTextEntryTarget(el('INPUT', 'text'))).toBe(true)
    expect(isTextEntryTarget(el('INPUT', 'search'))).toBe(true)
    expect(isTextEntryTarget(el('TEXTAREA'))).toBe(true)
    expect(isTextEntryTarget(el('SELECT'))).toBe(true)
    expect(isTextEntryTarget(el('DIV', '', true))).toBe(true)
    expect(isTextEntryTarget(el('INPUT', 'range'))).toBe(false)
    expect(isTextEntryTarget(el('BUTTON'))).toBe(false)
    expect(isTextEntryTarget(el('SECTION'))).toBe(false)
    expect(isTextEntryTarget(null)).toBe(false)
  })
})
