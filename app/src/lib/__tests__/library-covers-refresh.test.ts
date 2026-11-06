import { afterEach, describe, expect, it, vi } from 'vitest'
import * as commands from '../api/commands'
import type { EngineEventCallbacks } from '../api/commands'
import type { AlbumDto, TrackDto } from '../api/types'
import { LibraryStore } from '../stores/library.svelte'
import { PlayerStore } from '../stores/player.svelte'

const staleAlbum: AlbumDto = { album_artist: 'Art', album: 'Alb', year: 2020, track_count: 1, cover_id: null }
const freshAlbum: AlbumDto = { ...staleAlbum, cover_id: 'a'.repeat(64), dominant_color: '#334455' }

function trackWithCover(id: number): TrackDto {
  return { id, title: `t${id}`, album_artist: 'Art', album: 'Alb', cover_id: 'a'.repeat(64) } as TrackDto
}

function stubCatalog() {
  vi.spyOn(commands, 'apiLibraryFolders').mockResolvedValue([])
  vi.spyOn(commands, 'apiLibraryAlbums').mockResolvedValue([freshAlbum])
  vi.spyOn(commands, 'apiLibraryArtists').mockResolvedValue([])
  vi.spyOn(commands, 'apiLibraryQuarantinedTracks').mockResolvedValue([])
  return vi.spyOn(commands, 'apiLibraryTracks').mockResolvedValue({ items: [trackWithCover(1)], total: 1, offset: 0, limit: 500 })
}

afterEach(() => {
  vi.restoreAllMocks()
})

describe('library refresh after startup cover backfill', () => {
  it('reloads the open album detail with the fresh album and its tracks', async () => {
    const tracksSpy = stubCatalog()
    const lib = new LibraryStore()
    lib.activeView = 'album_detail'
    lib.selectedAlbum = staleAlbum
    lib.scanProgress = { processed: 3, total: 3 }
    await lib.refreshAfterCoverBackfill()
    expect(lib.selectedAlbum).toEqual(freshAlbum)
    expect(lib.albumDetailTracks.map((t) => t.cover_id)).toEqual(['a'.repeat(64)])
    expect(lib.scanProgress).toBeNull()
    expect(tracksSpy).toHaveBeenCalledWith({ album_artist: 'Art', album: 'Alb' }, 0, 500)
  })

  it('reloads album detail tracks when now playing was opened from album detail', async () => {
    stubCatalog()
    const lib = new LibraryStore()
    lib.activeView = 'now_playing'
    lib.previousView = 'album_detail'
    lib.selectedAlbum = staleAlbum
    await lib.refreshAfterCoverBackfill()
    expect(lib.albumDetailTracks).toHaveLength(1)
  })

  it('does not overwrite tracks of an album opened while the refresh was in flight', async () => {
    const tracksSpy = stubCatalog()
    const lib = new LibraryStore()
    lib.activeView = 'album_detail'
    lib.selectedAlbum = staleAlbum
    const page = { items: [trackWithCover(1)], total: 1, offset: 0, limit: 500 }
    tracksSpy.mockImplementation(async (filter) => {
      if (filter?.album === 'Alb') {
        lib.selectedAlbum = { album_artist: 'Other', album: 'Opened', year: null, track_count: 0 }
      }
      return page
    })
    await lib.refreshAfterCoverBackfill()
    expect(lib.selectedAlbum?.album).toBe('Opened')
    expect(lib.albumDetailTracks).toEqual([])
  })

  it('only refreshes the catalog in other views and keeps a running scan progress', async () => {
    const tracksSpy = stubCatalog()
    const lib = new LibraryStore()
    lib.activeView = 'albums'
    lib.selectedAlbum = staleAlbum
    lib.isScanning = true
    lib.scanProgress = { processed: 1, total: 9 }
    await lib.refreshAfterCoverBackfill()
    expect(lib.albums).toEqual([freshAlbum])
    expect(lib.selectedAlbum).toEqual(staleAlbum)
    expect(lib.albumDetailTracks).toEqual([])
    expect(lib.scanProgress).toEqual({ processed: 1, total: 9 })
    expect(tracksSpy).toHaveBeenCalledTimes(1)
    expect(tracksSpy).toHaveBeenCalledWith(null, 0, 200)
  })
})

describe('player subscription to library-covers-updated', () => {
  it('subscribes before pulling startup state, then refreshes the snapshot and notifies the library', async () => {
    const order: string[] = []
    const subscriptions: EngineEventCallbacks[] = []
    vi.spyOn(commands, 'subscribeEngineEvents').mockImplementation(async (cbs) => {
      order.push(cbs.onLibraryCoversUpdated ? 'covers-subscribed' : 'engine-subscribed')
      subscriptions.push(cbs)
      return []
    })
    vi.spyOn(commands, 'apiPendingOpenRequests').mockImplementation(async () => {
      order.push('pending-pulled')
      return { folder_prompts: [], notices: [], restored_queue_ids: [], restored_index: null, restored_position_ms: 0 }
    })
    const snapshotSpy = vi.spyOn(commands, 'apiPlayerSnapshot').mockResolvedValue(null)
    const onCovers = vi.fn()
    const player = new PlayerStore()
    await player.init(undefined, undefined, onCovers)
    expect(order).toEqual(['covers-subscribed', 'pending-pulled', 'engine-subscribed'])
    snapshotSpy.mockClear()
    subscriptions[0].onLibraryCoversUpdated?.({ updated: 4 })
    await Promise.resolve()
    expect(snapshotSpy).toHaveBeenCalledTimes(1)
    expect(onCovers).toHaveBeenCalledTimes(1)
  })
})

describe('player visibility while minimized or hidden', () => {
  it('is hidden while either the document is hidden or the window is minimized', () => {
    const player = new PlayerStore()
    player.setWindowMinimized(true)
    expect(player.isHidden).toBe(true)
    player.setDocumentHidden(false)
    expect(player.isHidden).toBe(true)
    player.setWindowMinimized(false)
    expect(player.isHidden).toBe(false)
    player.setDocumentHidden(true)
    expect(player.isHidden).toBe(true)
    player.setDocumentHidden(false)
    expect(player.isHidden).toBe(false)
  })

  it('refreshes the library after the first pull even when the pull fails', async () => {
    vi.spyOn(commands, 'apiPendingOpenRequests').mockRejectedValue(new Error('ipc down'))
    const onLibraryChanged = vi.fn()
    const player = new PlayerStore()
    await player.pullPendingOpenRequests(onLibraryChanged)
    expect(onLibraryChanged).toHaveBeenCalledTimes(1)
    expect(player.errorBanner).toContain('ipc down')
  })
})
