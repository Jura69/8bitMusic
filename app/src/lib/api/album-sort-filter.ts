import type { AlbumDto, TrackDto } from './types'

export type AlbumSort = 'name' | 'artist' | 'year' | 'recent'
export type AlbumFilter = 'all' | 'hires' | 'dsd' | 'lossy'

export const ALBUM_SORTS: readonly AlbumSort[] = ['name', 'artist', 'year', 'recent']
export const ALBUM_FILTERS: readonly AlbumFilter[] = ['all', 'hires', 'dsd', 'lossy']

function compareText(a: string, b: string): number {
  return a.localeCompare(b, 'vi', { sensitivity: 'base', numeric: true })
}

export function matchesAlbumFilter(album: AlbumDto, filter: AlbumFilter): boolean {
  switch (filter) {
    case 'all':
      return true
    case 'hires':
      return album.hi_res === true
    case 'dsd':
      return album.has_dsd === true
    case 'lossy':
      return album.all_lossy === true
  }
}

function compareAlbums(a: AlbumDto, b: AlbumDto, sort: AlbumSort): number {
  switch (sort) {
    case 'name':
      return compareText(a.album, b.album) || compareText(a.album_artist, b.album_artist)
    case 'artist':
      return compareText(a.album_artist, b.album_artist) || (a.year ?? 0) - (b.year ?? 0) || compareText(a.album, b.album)
    case 'year':
      return (b.year ?? -1) - (a.year ?? -1) || compareText(a.album, b.album)
    case 'recent':
      return (b.latest_track_id ?? 0) - (a.latest_track_id ?? 0)
  }
}

export function sortAndFilterAlbums(albums: readonly AlbumDto[], sort: AlbumSort, filter: AlbumFilter): AlbumDto[] {
  return albums
    .map((album, index) => ({ album, index }))
    .filter(({ album }) => matchesAlbumFilter(album, filter))
    .sort((x, y) => compareAlbums(x.album, y.album, sort) || x.index - y.index)
    .map(({ album }) => album)
}

export function albumsOfArtist(albums: readonly AlbumDto[], artist: string): AlbumDto[] {
  return albums.filter((a) => a.album_artist === artist)
}

export function appearsOnTracks(tracks: readonly TrackDto[], artist: string): TrackDto[] {
  return tracks.filter((t) => t.album_artist !== artist)
}

export function isAlbumSort(value: string | null): value is AlbumSort {
  return value !== null && (ALBUM_SORTS as readonly string[]).includes(value)
}

export function isAlbumFilter(value: string | null): value is AlbumFilter {
  return value !== null && (ALBUM_FILTERS as readonly string[]).includes(value)
}
