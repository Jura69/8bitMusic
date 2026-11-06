import { isAlbumFilter, isAlbumSort, type AlbumFilter, type AlbumSort } from '../api/album-sort-filter'
import type { ActiveView } from '../api/types'

export type NowPlayingMode = 'console' | 'cover'
export type SettingsTab = 'audio' | 'library'
export type CoverKeyAction = 'none' | 'to_console' | 'open_cover'

export const NOW_PLAYING_MODE_KEY = 'bitmusic.nowPlayingMode'
export const ALBUM_SORT_KEY = 'bitmusic.albumSort'
export const ALBUM_FILTER_KEY = 'bitmusic.albumFilter'

export interface PrefsStorage {
  getItem(key: string): string | null
  setItem(key: string, value: string): void
}

export interface CoverKeyInput {
  key: string
  ctrlKey: boolean
  altKey: boolean
  metaKey: boolean
  textEntryFocused: boolean
  dialogOpen: boolean
  activeView: ActiveView
  mode: NowPlayingMode
}

export interface FocusTargetDescriptor {
  tagName: string
  type?: string
  isContentEditable?: boolean
}

const NON_TEXT_INPUT_TYPES = new Set(['range', 'checkbox', 'radio', 'button', 'submit', 'reset', 'color', 'file'])

export function readNowPlayingMode(storage: PrefsStorage | null): NowPlayingMode {
  try {
    return storage?.getItem(NOW_PLAYING_MODE_KEY) === 'cover' ? 'cover' : 'console'
  } catch {
    return 'console'
  }
}

function writeNowPlayingMode(storage: PrefsStorage | null, mode: NowPlayingMode): void {
  try {
    storage?.setItem(NOW_PLAYING_MODE_KEY, mode)
  } catch {
    return
  }
}

export function browserStorage(): PrefsStorage | null {
  try {
    return typeof localStorage === 'undefined' ? null : localStorage
  } catch {
    return null
  }
}

function readPref(storage: PrefsStorage | null, key: string): string | null {
  try {
    return storage?.getItem(key) ?? null
  } catch {
    return null
  }
}

function writePref(storage: PrefsStorage | null, key: string, value: string): void {
  try {
    storage?.setItem(key, value)
  } catch {
    return
  }
}

export function isTextEntryTarget(target: FocusTargetDescriptor | null): boolean {
  if (!target) return false
  if (target.isContentEditable) return true
  const tag = target.tagName.toUpperCase()
  if (tag === 'TEXTAREA' || tag === 'SELECT') return true
  return tag === 'INPUT' && !NON_TEXT_INPUT_TYPES.has((target.type ?? '').toLowerCase())
}

export function decideCoverModeKey(input: CoverKeyInput): CoverKeyAction {
  if (input.ctrlKey || input.altKey || input.metaKey || input.textEntryFocused || input.dialogOpen) return 'none'
  if (input.key.toLowerCase() !== 'c') return 'none'
  return input.activeView === 'now_playing' && input.mode === 'cover' ? 'to_console' : 'open_cover'
}

export class UiPrefsStore {
  nowPlayingMode = $state<NowPlayingMode>('console')
  settingsTab = $state<SettingsTab>('audio')
  albumSort = $state<AlbumSort>('artist')
  albumFilter = $state<AlbumFilter>('all')
  private readonly storage: PrefsStorage | null

  constructor(storage: PrefsStorage | null = browserStorage()) {
    this.storage = storage
    this.nowPlayingMode = readNowPlayingMode(storage)
    const sort = readPref(storage, ALBUM_SORT_KEY)
    const filter = readPref(storage, ALBUM_FILTER_KEY)
    if (isAlbumSort(sort)) this.albumSort = sort
    if (isAlbumFilter(filter)) this.albumFilter = filter
  }

  setAlbumSort(sort: AlbumSort): void {
    this.albumSort = sort
    writePref(this.storage, ALBUM_SORT_KEY, sort)
  }

  setAlbumFilter(filter: AlbumFilter): void {
    this.albumFilter = filter
    writePref(this.storage, ALBUM_FILTER_KEY, filter)
  }

  setNowPlayingMode(mode: NowPlayingMode): void {
    this.nowPlayingMode = mode
    writeNowPlayingMode(this.storage, mode)
  }
}

export const uiPrefsStore = new UiPrefsStore()
