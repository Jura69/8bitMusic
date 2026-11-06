import { describe, expect, it } from 'vitest'
import { albumsOfArtist, appearsOnTracks, sortAndFilterAlbums } from '../api/album-sort-filter'
import type { AlbumDto, TrackDto } from '../api/types'

function album(album: string, artist: string, extra: Partial<AlbumDto> = {}): AlbumDto {
  return { album, album_artist: artist, year: null, track_count: 1, ...extra }
}

const LIB: AlbumDto[] = [
  album('Đêm trắng', 'Bảo', { year: 2001, latest_track_id: 10, hi_res: true }),
  album('Ánh sáng', 'An', { year: 2020, latest_track_id: 30, has_dsd: true }),
  album('Zebra', 'An', { year: null, latest_track_id: 20, all_lossy: true }),
  album('Bình minh', 'Cường', { year: 2020, latest_track_id: 5 }),
]

function names(list: AlbumDto[]): string[] {
  return list.map((a) => a.album)
}

describe('Album sort', () => {
  it('sorts by name with Vietnamese collation', () => {
    expect(names(sortAndFilterAlbums(LIB, 'name', 'all'))).toEqual(['Ánh sáng', 'Bình minh', 'Đêm trắng', 'Zebra'])
  })

  it('sorts by artist, then year, then name', () => {
    expect(names(sortAndFilterAlbums(LIB, 'artist', 'all'))).toEqual(['Zebra', 'Ánh sáng', 'Đêm trắng', 'Bình minh'])
  })

  it('sorts by year, newest first, missing years last', () => {
    expect(names(sortAndFilterAlbums(LIB, 'year', 'all'))).toEqual(['Ánh sáng', 'Bình minh', 'Đêm trắng', 'Zebra'])
  })

  it('sorts by recently added using the latest track id', () => {
    expect(names(sortAndFilterAlbums(LIB, 'recent', 'all'))).toEqual(['Ánh sáng', 'Zebra', 'Đêm trắng', 'Bình minh'])
  })

  it('keeps equal albums in their original order', () => {
    const twins = [album('Same', 'X', { latest_track_id: 1 }), album('Same', 'X', { latest_track_id: 1, year: 1 })]
    expect(sortAndFilterAlbums(twins, 'recent', 'all')).toEqual(twins)
  })
})

describe('Album filter', () => {
  it('keeps only Hi-Res, DSD or lossy albums', () => {
    expect(names(sortAndFilterAlbums(LIB, 'name', 'hires'))).toEqual(['Đêm trắng'])
    expect(names(sortAndFilterAlbums(LIB, 'name', 'dsd'))).toEqual(['Ánh sáng'])
    expect(names(sortAndFilterAlbums(LIB, 'name', 'lossy'))).toEqual(['Zebra'])
  })
})

describe('Artist page', () => {
  it('lists the albums of the album artist', () => {
    expect(names(albumsOfArtist(LIB, 'An'))).toEqual(['Ánh sáng', 'Zebra'])
  })

  it('keeps only guest tracks from albums of other artists', () => {
    const t = (id: number, albumArtist: string) => ({ id, album_artist: albumArtist }) as TrackDto
    expect(appearsOnTracks([t(1, 'An'), t(2, 'Bảo'), t(3, 'An')], 'An').map((x) => x.id)).toEqual([2])
  })
})
