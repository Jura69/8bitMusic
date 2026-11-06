import { afterEach, describe, expect, it, vi } from 'vitest'
import * as commands from '../api/commands'
import type { AlbumDto, TrackDto } from '../api/types'
import { LibraryStore } from '../stores/library.svelte'

const ALBUM: AlbumDto = { album: 'First', album_artist: 'A', year: null, track_count: 1 }

function track(id: number, albumArtist: string): TrackDto {
  return { id, album_artist: albumArtist, artist: 'A' } as TrackDto
}

afterEach(() => {
  vi.restoreAllMocks()
})

describe('Library navigation', () => {
  it('returns from an album opened on the artist page to that artist page', async () => {
    const tracks = vi.spyOn(commands, 'apiLibraryTracks').mockResolvedValue({ items: [], total: 0, offset: 0, limit: 500 })
    const store = new LibraryStore()
    store.activeView = 'artists'
    await store.openArtistDetail('A')
    expect(store.activeView).toBe('artist_detail')
    expect(tracks).toHaveBeenCalledWith({ artist: 'A' }, 0, expect.any(Number))
    await store.openAlbumDetail(ALBUM)
    expect(store.activeView).toBe('album_detail')
    store.closeAlbumDetail()
    expect(store.activeView).toBe('artist_detail')
    store.closeArtistDetail()
    expect(store.activeView).toBe('artists')
  })

  it('returns from an album opened on the album grid to the grid', async () => {
    vi.spyOn(commands, 'apiLibraryTracks').mockResolvedValue({ items: [], total: 0, offset: 0, limit: 500 })
    const store = new LibraryStore()
    store.activeView = 'albums'
    await store.openAlbumDetail(ALBUM)
    store.closeAlbumDetail()
    expect(store.activeView).toBe('albums')
  })

  it('keeps only guest tracks in the artist page "appears on" list', async () => {
    vi.spyOn(commands, 'apiLibraryTracks').mockResolvedValue({
      items: [track(1, 'A'), track(2, 'B')],
      total: 2,
      offset: 0,
      limit: 500,
    })
    const store = new LibraryStore()
    await store.openArtistDetail('A')
    expect(store.artistAppearsOn.map((t) => t.id)).toEqual([2])
  })
})
