import {
  apiLibraryAddFolder, apiLibraryAlbums, apiLibraryArtists, apiLibraryFolders,
  apiLibraryQuarantinedTracks, apiLibraryRemoveFolder, apiLibraryRescan,
  apiLibrarySearch, apiLibraryTracks,
} from '../api/commands'
import { appearsOnTracks } from '../api/album-sort-filter'
import type {
  ActiveView, AlbumDto, ArtistDto, FolderDto, QuarantinedTrackDto,
  ScanProgressPayload, ScanReportDto, TrackDto, TrackFilterDto,
} from '../api/types'

export const TRACK_PAGE_SIZE = 200
export const CATALOG_PAGE_SIZE = 500
export const SEARCH_DEBOUNCE_MS = 150

export async function fetchAllCatalogPages<T>(
  fetchPage: (offset: number, limit: number) => Promise<T[]>,
  pageSize = CATALOG_PAGE_SIZE,
): Promise<T[]> {
  const all: T[] = []
  for (let offset = 0; ; offset += pageSize) {
    const page = await fetchPage(offset, pageSize)
    all.push(...page)
    if (page.length < pageSize) return all
  }
}

export async function fetchAllTracks(filter: TrackFilterDto, pageSize = CATALOG_PAGE_SIZE): Promise<TrackDto[]> {
  return fetchAllCatalogPages(async (offset, limit) => {
    const page = await apiLibraryTracks(filter, offset, limit)
    return page.items
  }, pageSize)
}

export async function fetchAllAlbumTracks(
  album: Pick<AlbumDto, 'album_artist' | 'album'>,
  pageSize = CATALOG_PAGE_SIZE,
): Promise<TrackDto[]> {
  return fetchAllTracks({ album_artist: album.album_artist, album: album.album }, pageSize)
}

export class LibraryStore {
  activeView = $state<ActiveView>('tracks')
  previousView = $state<ActiveView>('tracks')
  folders = $state<FolderDto[]>([])
  catalogLoaded = $state(false)
  albums = $state<AlbumDto[]>([])
  artists = $state<ArtistDto[]>([])
  quarantined = $state<QuarantinedTrackDto[]>([])
  selectedAlbum = $state<AlbumDto | null>(null)
  albumReturnView = $state<ActiveView>('albums')
  selectedArtist = $state<string | null>(null)
  artistAppearsOn = $state<TrackDto[]>([])
  albumDetailTracks = $state<TrackDto[]>([])
  totalTracks = $state<number>(0)
  loadedTracks = $state<Record<number, TrackDto>>({})
  filter = $state<TrackFilterDto | null>(null)
  searchQuery = $state<string>('')
  searchResults = $state<TrackDto[]>([])
  isSearching = $state<boolean>(false)
  scanProgress = $state<ScanProgressPayload | null>(null)
  isScanning = $state<boolean>(false)
  lastScanReport = $state<ScanReportDto | null>(null)
  errorBanner = $state<string | null>(null)

  private loadingPages: Record<number, boolean> = {}
  private searchTimer: ReturnType<typeof setTimeout> | null = null

  async refreshCatalog(): Promise<void> {
    try {
      const [folders, albums, artists, quarantined] = await Promise.all([
        apiLibraryFolders(),
        fetchAllCatalogPages(apiLibraryAlbums, CATALOG_PAGE_SIZE),
        fetchAllCatalogPages(apiLibraryArtists, CATALOG_PAGE_SIZE),
        apiLibraryQuarantinedTracks(),
      ])
      this.folders = folders
      this.albums = albums
      this.artists = artists
      this.quarantined = quarantined
      this.catalogLoaded = true
      await this.resetAndLoadFirstPage()
    } catch (err) {
      this.errorBanner = String(err)
    }
  }

  async openAlbumDetail(album: AlbumDto): Promise<void> {
    if (this.activeView !== 'album_detail') {
      this.albumReturnView = this.activeView === 'artist_detail' ? 'artist_detail' : 'albums'
    }
    this.selectedAlbum = album
    this.albumDetailTracks = []
    this.activeView = 'album_detail'
    try {
      this.albumDetailTracks = await fetchAllAlbumTracks(album, CATALOG_PAGE_SIZE)
    } catch (err) {
      this.errorBanner = String(err)
    }
  }

  async refreshAfterCoverBackfill(): Promise<void> {
    if (!this.isScanning) this.scanProgress = null
    await this.refreshCatalog()
    const shown = this.selectedAlbum
    const detailVisible = this.activeView === 'album_detail'
      || (this.activeView === 'now_playing' && this.previousView === 'album_detail')
    if (!shown || !detailVisible) return
    const sameAlbum = (a: AlbumDto | null) => a?.album_artist === shown.album_artist && a?.album === shown.album
    const fresh = this.albums.find(sameAlbum)
    if (!sameAlbum(this.selectedAlbum)) return
    if (fresh) this.selectedAlbum = fresh
    try {
      const tracks = await fetchAllAlbumTracks(fresh ?? shown, CATALOG_PAGE_SIZE)
      if (sameAlbum(this.selectedAlbum)) this.albumDetailTracks = tracks
    } catch (err) {
      this.errorBanner = String(err)
    }
  }

  closeAlbumDetail(): void { this.activeView = this.albumReturnView }
  async openArtistDetail(artist: string): Promise<void> {
    this.selectedArtist = artist
    this.artistAppearsOn = []
    this.activeView = 'artist_detail'
    try {
      const tracks = await fetchAllTracks({ artist })
      if (this.selectedArtist === artist) this.artistAppearsOn = appearsOnTracks(tracks, artist)
    } catch (err) {
      this.errorBanner = String(err)
    }
  }
  closeArtistDetail(): void { this.activeView = 'artists' }
  openNowPlaying(): void {
    if (this.activeView !== 'now_playing') this.previousView = this.activeView
    this.activeView = 'now_playing'
  }
  closeNowPlaying(): void {
    this.activeView = this.previousView === 'now_playing' ? 'tracks' : this.previousView
  }
  async resetAndLoadFirstPage(): Promise<void> {
    this.loadingPages = {}
    this.loadedTracks = {}
    await this.loadPage(0)
  }

  async loadPage(pageIndex: number): Promise<void> {
    if (this.loadingPages[pageIndex]) return
    this.loadingPages[pageIndex] = true
    const offset = pageIndex * TRACK_PAGE_SIZE
    try {
      const page = await apiLibraryTracks(this.filter, offset, TRACK_PAGE_SIZE)
      this.totalTracks = page.total
      const nextMap: Record<number, TrackDto> = { ...this.loadedTracks }
      page.items.forEach((item, idx) => (nextMap[offset + idx] = item))
      this.loadedTracks = nextMap
    } catch (err) {
      this.errorBanner = String(err)
    } finally {
      delete this.loadingPages[pageIndex]
    }
  }

  ensureRangeLoaded(startIndex: number, endIndex: number): void {
    if (this.isScanning || this.totalTracks === 0) return
    const firstPage = Math.max(0, Math.floor(startIndex / TRACK_PAGE_SIZE))
    const lastPage = Math.max(0, Math.floor(endIndex / TRACK_PAGE_SIZE))
    for (let p = firstPage; p <= lastPage; p++) {
      const firstRow = p * TRACK_PAGE_SIZE
      if (firstRow < this.totalTracks && !this.loadedTracks[firstRow]) void this.loadPage(p)
    }
  }

  getTrackAt(index: number): TrackDto | undefined { return this.loadedTracks[index] }
  loadedTrackIds(): number[] {
    return Object.keys(this.loadedTracks).map(Number).sort((a, b) => a - b).map((k) => this.loadedTracks[k].id)
  }
  async setFilter(nextFilter: TrackFilterDto | null): Promise<void> {
    this.filter = nextFilter
    this.activeView = 'tracks'
    await this.resetAndLoadFirstPage()
  }
  handleScanProgress(payload: ScanProgressPayload): void { this.scanProgress = payload }

  setSearchQuery(q: string): void {
    this.searchQuery = q
    if (this.searchTimer !== null) clearTimeout(this.searchTimer)
    const trimmed = q.trim()
    if (!trimmed) {
      this.searchResults = []
      this.isSearching = false
      return
    }
    this.isSearching = true
    this.searchTimer = setTimeout(() => void this.runSearchNow(trimmed), SEARCH_DEBOUNCE_MS)
  }

  async runSearchNow(trimmed: string): Promise<void> {
    try { this.searchResults = await apiLibrarySearch(trimmed, 0, 200) }
    catch (err) { this.errorBanner = String(err) }
    finally { this.isSearching = false }
  }

  async addFolder(): Promise<void> {
    await this.runScanTask(async () => {
      const rep = await apiLibraryAddFolder()
      if (rep) { this.lastScanReport = rep; await this.refreshCatalog() }
    })
  }

  async removeFolder(folderId: number): Promise<void> {
    try { await apiLibraryRemoveFolder(folderId); await this.refreshCatalog() }
    catch (err) { this.errorBanner = String(err) }
  }

  async rescan(): Promise<void> {
    await this.runScanTask(async () => {
      this.lastScanReport = await apiLibraryRescan()
      await this.refreshCatalog()
    })
  }

  private async runScanTask(task: () => Promise<void>): Promise<void> {
    try {
      this.isScanning = true; this.scanProgress = null
      await task()
    } catch (err) {
      this.errorBanner = String(err)
    } finally {
      this.isScanning = false; this.scanProgress = null
    }
  }
}

export const libraryStore = new LibraryStore()
