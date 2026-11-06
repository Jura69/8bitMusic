import type { ActiveView, OutputDeviceDto } from './types'

export function activeDeviceName(devices: readonly OutputDeviceDto[], deviceId: string | null): string | null {
  const found = deviceId ? devices.find((d) => d.id === deviceId) : devices.find((d) => d.is_default)
  return found?.name ?? deviceId
}

export type SidebarNavId = 'tracks' | 'albums' | 'artists'

export function isNavActive(id: SidebarNavId, active: ActiveView, previous: ActiveView): boolean {
  if (active === id) return true
  if (active === 'album_detail') return id === (previous === 'artists' ? 'artists' : 'albums')
  return false
}

export function isPlaylistNavActive(
  playlistId: number,
  selectedPlaylistId: number | null,
  active: ActiveView,
): boolean {
  return active === 'playlist' && selectedPlaylistId === playlistId
}

const FRIENDLY_NAME_WITH_DEVICE = /^[^()]+\((.+)\)\s*$/
const MAX_BADGE_NAME = 24

export function shortDeviceName(name: string | null | undefined): string | null {
  const trimmed = (name ?? '').trim()
  if (!trimmed) return null
  const inner = FRIENDLY_NAME_WITH_DEVICE.exec(trimmed)?.[1]?.trim() || trimmed
  return inner.length > MAX_BADGE_NAME ? `${inner.slice(0, MAX_BADGE_NAME - 1)}…` : inner
}
