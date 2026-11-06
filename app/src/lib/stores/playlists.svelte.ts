import { LIBRARY_COPY_VI } from '../api/copy/library-copy-vi'
import {
  apiPlaylistAddTracks,
  apiPlaylistCreate,
  apiPlaylistDelete,
  apiPlaylistExportM3u8,
  apiPlaylistItems,
  apiPlaylistList,
  apiPlaylistMoveItem,
  apiPlaylistRemoveItem,
  apiPlaylistRename,
} from '../api/commands'
import type { PlaylistDto, PlaylistItemDto } from '../api/types'

export class PlaylistsStore {
  playlists = $state<PlaylistDto[]>([])
  selectedPlaylistId = $state<number | null>(null)
  items = $state<PlaylistItemDto[]>([])
  lastExportedPath = $state<string | null>(null)
  statusMessage = $state<string | null>(null)
  errorBanner = $state<string | null>(null)

  async refreshPlaylists(): Promise<void> {
    try {
      this.playlists = await apiPlaylistList()
      if (
        this.selectedPlaylistId === null &&
        this.playlists.length > 0
      ) {
        await this.selectPlaylist(this.playlists[0].id)
      } else if (this.selectedPlaylistId !== null) {
        await this.loadItems(this.selectedPlaylistId)
      }
    } catch (err) {
      this.errorBanner = String(err)
    }
  }

  async selectPlaylist(id: number | null): Promise<void> {
    this.selectedPlaylistId = id
    if (id === null) {
      this.items = []
      return
    }
    await this.loadItems(id)
  }

  async loadItems(playlistId: number): Promise<void> {
    try {
      this.items = await apiPlaylistItems(playlistId)
    } catch (err) {
      this.errorBanner = String(err)
    }
  }

  async createPlaylist(name: string): Promise<number | null> {
    const trimmed = name.trim()
    if (!trimmed) return null
    try {
      const id = await apiPlaylistCreate(trimmed)
      await this.refreshPlaylists()
      await this.selectPlaylist(id)
      this.statusMessage = LIBRARY_COPY_VI.playlistCreated(trimmed)
      return id
    } catch (err) {
      this.errorBanner = String(err)
      return null
    }
  }

  async renamePlaylist(playlistId: number, newName: string): Promise<void> {
    const trimmed = newName.trim()
    if (!trimmed) return
    try {
      await apiPlaylistRename(playlistId, trimmed)
      await this.refreshPlaylists()
      this.statusMessage = LIBRARY_COPY_VI.playlistRenamed(trimmed)
    } catch (err) {
      this.errorBanner = String(err)
    }
  }

  async deletePlaylist(playlistId: number): Promise<void> {
    try {
      await apiPlaylistDelete(playlistId)
      if (this.selectedPlaylistId === playlistId) {
        this.selectedPlaylistId = null
        this.items = []
      }
      await this.refreshPlaylists()
      this.statusMessage = LIBRARY_COPY_VI.playlistDeleted
    } catch (err) {
      this.errorBanner = String(err)
    }
  }

  async addTracks(playlistId: number, trackIds: number[]): Promise<void> {
    if (trackIds.length === 0) return
    try {
      await apiPlaylistAddTracks(playlistId, trackIds)
      if (this.selectedPlaylistId === playlistId) {
        await this.loadItems(playlistId)
      }
      this.statusMessage = LIBRARY_COPY_VI.playlistTracksAdded(trackIds.length)
    } catch (err) {
      this.errorBanner = String(err)
    }
  }

  async removeItem(itemId: number): Promise<void> {
    try {
      await apiPlaylistRemoveItem(itemId)
      if (this.selectedPlaylistId !== null) {
        await this.loadItems(this.selectedPlaylistId)
      }
    } catch (err) {
      this.errorBanner = String(err)
    }
  }

  async moveItem(itemId: number, newPosition: number): Promise<void> {
    if (this.selectedPlaylistId === null) return
    try {
      await apiPlaylistMoveItem(this.selectedPlaylistId, itemId, newPosition)
      await this.loadItems(this.selectedPlaylistId)
    } catch (err) {
      this.errorBanner = String(err)
    }
  }

  async exportM3u8(playlistId: number): Promise<void> {
    try {
      const savedPath = await apiPlaylistExportM3u8(playlistId)
      if (savedPath) {
        this.lastExportedPath = savedPath
        this.statusMessage = LIBRARY_COPY_VI.playlistExported(savedPath)
      }
    } catch (err) {
      this.errorBanner = String(err)
    }
  }
}

export const playlistsStore = new PlaylistsStore()
