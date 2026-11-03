import {
  apiLibraryAddFolder,
  apiLibraryAlbums,
  apiLibraryArtists,
  apiLibraryFolders,
  apiLibraryQuarantinedTracks,
  apiLibraryRemoveFolder,
  apiLibraryRescan,
  apiLibrarySearch,
  apiLibraryTracks,
} from '../api/commands'
import type {
  ActiveView,
  AlbumDto,
  ArtistDto,
  FolderDto,
  QuarantinedTrackDto,
  ScanProgressPayload,
  ScanReportDto,
  TrackDto,
  TrackFilterDto,
} from '../api/types'

export const TRACK_PAGE_SIZE = 200
export const SEARCH_DEBOUNCE_MS = 150

export class LibraryStore {
  activeView = $state<ActiveView>('tracks')
  folders = $state<FolderDto[]>([])
  albums = $state<AlbumDto[]>([])
  artists = $state<ArtistDto[]>([])
  quarantined = $state<QuarantinedTrackDto[]>([])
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
        apiLibraryAlbums(0, 1000),
        apiLibraryArtists(0, 1000),
        apiLibraryQuarantinedTracks(),
      ])
      this.folders = folders
      this.albums = albums
      this.artists = artists
      this.quarantined = quarantined
      await this.resetAndLoadFirstPage()
    } catch (err) {
      this.errorBanner = String(err)
    }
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
      page.items.forEach((item, idx) => {
        nextMap[offset + idx] = item
      })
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
      const firstRowOfPage = p * TRACK_PAGE_SIZE
      if (firstRowOfPage < this.totalTracks && !this.loadedTracks[firstRowOfPage]) {
        void this.loadPage(p)
      }
    }
  }

  getTrackAt(index: number): TrackDto | undefined {
    return this.loadedTracks[index]
  }

  loadedTrackIds(): number[] {
    return Object.keys(this.loadedTracks)
      .map(Number)
      .sort((a, b) => a - b)
      .map((k) => this.loadedTracks[k].id)
  }

  async setFilter(nextFilter: TrackFilterDto | null): Promise<void> {
    this.filter = nextFilter
    this.activeView = 'tracks'
    await this.resetAndLoadFirstPage()
  }

  setSearchQuery(q: string): void {
    this.searchQuery = q
    if (this.searchTimer !== null) {
      clearTimeout(this.searchTimer)
      this.searchTimer = null
    }
    const trimmed = q.trim()
    if (!trimmed) {
      this.searchResults = []
      this.isSearching = false
      return
    }
    this.isSearching = true
    this.searchTimer = setTimeout(() => {
      void this.runSearchNow(trimmed)
    }, SEARCH_DEBOUNCE_MS)
  }

  async runSearchNow(trimmed: string): Promise<void> {
    try {
      this.searchResults = await apiLibrarySearch(trimmed, 0, 200)
    } catch (err) {
      this.errorBanner = String(err)
    } finally {
      this.isSearching = false
    }
  }

  handleScanProgress(payload: ScanProgressPayload): void {
    this.scanProgress = payload
  }

  async addFolder(): Promise<void> {
    try {
      this.isScanning = true
      this.scanProgress = null
      const rep = await apiLibraryAddFolder()
      if (rep) {
        this.lastScanReport = rep
        await this.refreshCatalog()
      }
    } catch (err) {
      this.errorBanner = String(err)
    } finally {
      this.isScanning = false
      this.scanProgress = null
    }
  }

  async removeFolder(folderId: number): Promise<void> {
    try {
      await apiLibraryRemoveFolder(folderId)
      await this.refreshCatalog()
    } catch (err) {
      this.errorBanner = String(err)
    }
  }

  async rescan(): Promise<void> {
    try {
      this.isScanning = true
      this.scanProgress = null
      this.lastScanReport = await apiLibraryRescan()
      // Only refresh list once scan finishes so virtual table does not jump mid-scan
      await this.refreshCatalog()
    } catch (err) {
      this.errorBanner = String(err)
    } finally {
      this.isScanning = false
      this.scanProgress = null
    }
  }
}

export const libraryStore = new LibraryStore()
