import { describe, expect, it } from 'vitest'
import { activeDeviceName, isNavActive, isPlaylistNavActive, shortDeviceName } from '../api/app-nav-logic'
import { SHELL_COPY_VI } from '../api/copy/player-copy-vi'
import type { OutputDeviceDto } from '../api/types'
import { currentOutputMode, formatDeviceBadge } from '../stores/compat.svelte'

function device(id: string, name: string, isDefault = false): OutputDeviceDto {
  return {
    id,
    name,
    backend: 'wasapi_exclusive',
    is_default: isDefault,
    dll_path: null,
    dop_enabled: false,
    is_known_dop: false,
  }
}

describe('Sidebar navigation state', () => {
  it('marks the matching library entry active', () => {
    expect(isNavActive('tracks', 'tracks', 'tracks')).toBe(true)
    expect(isNavActive('albums', 'tracks', 'tracks')).toBe(false)
    expect(isNavActive('artists', 'artists', 'tracks')).toBe(true)
  })

  it('keeps Album active on an album page opened from the album grid', () => {
    expect(isNavActive('albums', 'album_detail', 'albums')).toBe(true)
    expect(isNavActive('artists', 'album_detail', 'albums')).toBe(false)
  })

  it('keeps Nghệ sĩ active on an album page opened from the artist grid', () => {
    expect(isNavActive('artists', 'album_detail', 'artists')).toBe(true)
    expect(isNavActive('albums', 'album_detail', 'artists')).toBe(false)
  })

  it('never marks a library entry active on settings, now playing or a playlist', () => {
    for (const view of ['settings', 'now_playing', 'playlist'] as const) {
      expect(isNavActive('tracks', view, 'tracks')).toBe(false)
      expect(isNavActive('albums', view, 'albums')).toBe(false)
    }
  })

  it('marks only the open playlist active', () => {
    expect(isPlaylistNavActive(3, 3, 'playlist')).toBe(true)
    expect(isPlaylistNavActive(3, 4, 'playlist')).toBe(false)
    expect(isPlaylistNavActive(3, 3, 'tracks')).toBe(false)
  })
})

describe('Topbar device badge', () => {
  it('shows the short device name and the mode for ASIO, Exclusive and Shared', () => {
    expect(formatDeviceBadge('ONIX_XI1 ASIO', 'asio', 'asio')).toMatchObject({
      deviceText: 'ONIX_XI1 ASIO',
      modeText: 'ASIO',
      isShared: false,
    })
    expect(formatDeviceBadge('Speakers (ONIX XI1)', 'wasapi_exclusive', 'wasapi_exclusive')).toMatchObject({
      deviceText: 'ONIX XI1',
      modeText: 'Exclusive',
      isShared: false,
    })
    const shared = formatDeviceBadge('Speakers (ONIX XI1)', 'wasapi_exclusive', 'wasapi_shared')
    expect(shared).toMatchObject({ modeText: 'Shared', isShared: true })
    expect(shared.ariaLabel).toContain('ONIX XI1')
  })

  it('says no device is chosen when there is none', () => {
    expect(formatDeviceBadge(null, 'wasapi_exclusive', 'null').deviceText).toBe(SHELL_COPY_VI.noDevice)
  })

  it('derives the mode from the effective backend first', () => {
    expect(currentOutputMode('asio', 'wasapi_shared')).toBe('shared')
    expect(currentOutputMode('wasapi_exclusive', 'asio')).toBe('asio')
    expect(currentOutputMode('wasapi_exclusive', 'wasapi_exclusive')).toBe('exclusive')
  })

  it('shortens long names and resolves the Windows default device', () => {
    expect(shortDeviceName('  ')).toBeNull()
    expect(shortDeviceName('Realtek High Definition Audio Device Output')?.endsWith('…')).toBe(true)
    const list = [device('a', 'Speakers (Realtek)'), device('b', 'Speakers (ONIX XI1)', true)]
    expect(activeDeviceName(list, null)).toBe('Speakers (ONIX XI1)')
    expect(activeDeviceName(list, 'a')).toBe('Speakers (Realtek)')
    expect(activeDeviceName([], 'ONIX_XI1 ASIO')).toBe('ONIX_XI1 ASIO')
  })
})
