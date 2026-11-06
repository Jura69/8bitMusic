import { Channel, invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type {
  AlbumDto,
  AppSettings,
  ArtistDto,
  BackendChoice,
  BitPerfectDto,
  CompatAction,
  DroppedFolderPromptDto,
  DsdModeChoice,
  EndpointChoiceDto,
  EndpointVolumeRevertedPayload,
  EndpointVolumeStatusDto,
  FolderDto,
  IncompatPayload,
  LibraryCoversUpdatedPayload,
  OutputDeviceDto,
  PendingOpenRequestsDto,
  PlaybackTick,
  PlayerSnapshotDto,
  PlayerTransportState,
  PlaylistDto,
  PlaylistItemDto,
  QuarantinedTrackDto,
  ReconnectPromptDto,
  ScanProgressPayload,
  ScanReportDto,
  TrackDto,
  TrackFilterDto,
  TracksPageDto,
  VolumeCapsDto,
} from './types'

function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window
}

export async function apiLibraryFolders(): Promise<FolderDto[]> {
  if (!isTauriRuntime()) return []
  return invoke<FolderDto[]>('library_folders')
}

export async function apiLibraryAddFolder(): Promise<ScanReportDto | null> {
  if (!isTauriRuntime()) return null
  return invoke<ScanReportDto | null>('library_add_folder')
}

export async function apiLibraryRemoveFolder(folderId: number): Promise<void> {
  if (!isTauriRuntime()) return
  return invoke<void>('library_remove_folder', { folderId })
}

export async function apiLibraryRescan(): Promise<ScanReportDto> {
  if (!isTauriRuntime()) {
    return {
      total_files_seen: 0,
      tags_read_count: 0,
      skipped_unchanged_count: 0,
      quarantined_count: 0,
      missing_marked_count: 0,
      relinked_playlist_items: 0,
    }
  }
  return invoke<ScanReportDto>('library_rescan')
}

export async function apiLibraryAlbums(offset = 0, limit = 500): Promise<AlbumDto[]> {
  if (!isTauriRuntime()) return []
  return invoke<AlbumDto[]>('library_albums', { offset, limit })
}

export async function apiLibraryArtists(offset = 0, limit = 500): Promise<ArtistDto[]> {
  if (!isTauriRuntime()) return []
  return invoke<ArtistDto[]>('library_artists', { offset, limit })
}

export async function apiLibraryTracks(
  filter: TrackFilterDto | null,
  offset: number,
  limit: number,
): Promise<TracksPageDto> {
  if (!isTauriRuntime()) return { total: 0, offset, limit, items: [] }
  return invoke<TracksPageDto>('library_tracks', { filter, offset, limit })
}

export async function apiLibrarySearch(
  q: string,
  offset = 0,
  limit = 200,
): Promise<TrackDto[]> {
  if (!isTauriRuntime()) return []
  return invoke<TrackDto[]>('library_search', { q, offset, limit })
}

export async function apiLibraryQuarantinedTracks(): Promise<QuarantinedTrackDto[]> {
  if (!isTauriRuntime()) return []
  return invoke<QuarantinedTrackDto[]>('library_quarantined_tracks')
}

export async function apiPlaylistCreate(name: string): Promise<number> {
  return invoke<number>('playlist_create', { name })
}

export async function apiPlaylistRename(playlistId: number, newName: string): Promise<void> {
  return invoke<void>('playlist_rename', { playlistId, newName })
}

export async function apiPlaylistDelete(playlistId: number): Promise<void> {
  return invoke<void>('playlist_delete', { playlistId })
}

export async function apiPlaylistAddTracks(
  playlistId: number,
  trackIds: number[],
): Promise<number[]> {
  return invoke<number[]>('playlist_add_tracks', { playlistId, trackIds })
}

export async function apiPlaylistRemoveItem(itemId: number): Promise<void> {
  return invoke<void>('playlist_remove_item', { itemId })
}

export async function apiPlaylistMoveItem(
  playlistId: number,
  itemId: number,
  newPosition: number,
): Promise<void> {
  return invoke<void>('playlist_move_item', { playlistId, itemId, newPosition })
}

export async function apiPlaylistList(): Promise<PlaylistDto[]> {
  if (!isTauriRuntime()) return []
  return invoke<PlaylistDto[]>('playlist_list')
}

export async function apiPlaylistItems(playlistId: number): Promise<PlaylistItemDto[]> {
  if (!isTauriRuntime()) return []
  return invoke<PlaylistItemDto[]>('playlist_items', { playlistId })
}

export async function apiPlaylistExportM3u8(playlistId: number): Promise<string | null> {
  if (!isTauriRuntime()) return null
  return invoke<string | null>('playlist_export_m3u8', { playlistId })
}

export async function apiOutputDevices(backend: BackendChoice): Promise<OutputDeviceDto[]> {
  if (!isTauriRuntime()) return []
  return invoke<OutputDeviceDto[]>('output_devices', { backend })
}

export async function apiOutputSelect(
  backend: BackendChoice,
  deviceId: string | null,
  dsdMode: DsdModeChoice,
): Promise<AppSettings> {
  return invoke<AppSettings>('output_select', { backend, deviceId, dsdMode })
}

export async function apiOutputSetDopEnabled(
  deviceId: string,
  enabled: boolean,
): Promise<AppSettings> {
  return invoke<AppSettings>('output_set_dop_enabled', { deviceId, enabled })
}

export async function apiOutputApplyCompatAction(
  action: CompatAction,
  deviceId: string | null,
): Promise<AppSettings> {
  return invoke<AppSettings>('output_apply_compat_action', { action, deviceId })
}

export async function apiOutputSettings(): Promise<AppSettings> {
  if (!isTauriRuntime()) {
    return {
      backend: 'wasapi_exclusive',
      device_id: null,
      dsd_mode: 'dop',
      dop_enabled_devices: [],
      shared_devices: [],
    }
  }
  return invoke<AppSettings>('output_settings')
}

export async function apiEndpointVolumeStatus(): Promise<EndpointVolumeStatusDto | null> {
  if (!isTauriRuntime()) return null
  return invoke<EndpointVolumeStatusDto>('endpoint_volume_status')
}

export async function apiEndpointVolumeSetLock(
  endpointId: string,
  lock: boolean,
): Promise<EndpointVolumeStatusDto | null> {
  if (!isTauriRuntime()) return null
  return invoke<EndpointVolumeStatusDto>('endpoint_volume_set_lock', { endpointId, lock })
}

export async function apiEndpointVolumeLink(
  asioName: string,
  endpointId: string | null,
): Promise<void> {
  if (!isTauriRuntime()) return
  await invoke('endpoint_volume_link', { asioName, endpointId })
}

export async function apiEndpointVolumeChoices(): Promise<EndpointChoiceDto[]> {
  if (!isTauriRuntime()) return []
  return invoke<EndpointChoiceDto[]>('endpoint_volume_choices')
}

export async function apiPlayerSnapshot(): Promise<PlayerSnapshotDto | null> {
  if (!isTauriRuntime()) return null
  return invoke<PlayerSnapshotDto>('player_snapshot')
}

export async function apiPlayerLoad(trackIds: number[], startIndex: number): Promise<void> {
  return invoke<void>('player_load', { trackIds, startIndex })
}

export async function apiPlayerPlay(): Promise<void> {
  return invoke<void>('player_play')
}

export async function apiPlayerPause(): Promise<void> {
  return invoke<void>('player_pause')
}

export async function apiPlayerResume(): Promise<void> {
  return invoke<void>('player_resume')
}

export async function apiPlayerStop(): Promise<void> {
  return invoke<void>('player_stop')
}

export async function apiPlayerNext(): Promise<void> {
  return invoke<void>('player_next')
}

export async function apiPlayerPrevious(): Promise<void> {
  return invoke<void>('player_previous')
}

export async function apiPlayerSeek(ms: number): Promise<void> {
  return invoke<void>('player_seek', { ms })
}

export async function apiPlayerSetVolume(db: number): Promise<void> {
  return invoke<void>('player_set_volume', { db })
}

export async function apiSubscribePlayback(
  onTick: (tick: PlaybackTick) => void,
): Promise<void> {
  if (!isTauriRuntime()) return
  const channel = new Channel<PlaybackTick>()
  channel.onmessage = onTick
  await invoke<void>('subscribe_playback', { channel })
}

export async function apiPendingOpenRequests(): Promise<PendingOpenRequestsDto> {
  if (!isTauriRuntime()) {
    return {
      folder_prompts: [] as DroppedFolderPromptDto[],
      notices: [],
      restored_queue_ids: [],
      restored_index: null,
      restored_position_ms: 0,
    }
  }
  return invoke<PendingOpenRequestsDto>('pending_open_requests')
}

export async function apiLibraryAddDroppedFolder(
  token: number,
): Promise<ScanReportDto | null> {
  if (!isTauriRuntime()) return null
  return invoke<ScanReportDto>('library_add_dropped_folder', { token })
}

export async function apiLibraryDismissDroppedFolder(
  token: number,
): Promise<boolean> {
  if (!isTauriRuntime()) return false
  return invoke<boolean>('library_dismiss_dropped_folder', { token })
}

export interface EngineEventCallbacks {
  onTrackChanged?: (payload: { track_id: number; index: number }) => void
  onStateChanged?: (payload: { state: PlayerTransportState }) => void
  onOutputError?: (payload: { message: string }) => void
  onOutputIncompat?: (payload: IncompatPayload) => void
  onDevicesChanged?: (payload: { default_label?: string | null }) => void
  onDeviceReconnected?: (payload: ReconnectPromptDto) => void
  onBitPerfectChanged?: (payload: BitPerfectDto) => void
  onVolumeCapsChanged?: (payload: VolumeCapsDto) => void
  onFormatReopened?: (payload: { gap_ms: number; device_label: string }) => void
  onScanProgress?: (payload: ScanProgressPayload) => void
  onOpenRequestsUpdated?: (payload: { source?: string; imported_ids?: number[] }) => void
  onLibraryCoversUpdated?: (payload: LibraryCoversUpdatedPayload) => void
  onWindowMinimizedChanged?: (payload: { minimized: boolean }) => void
  onEndpointVolumeChanged?: (payload: EndpointVolumeStatusDto) => void
  onEndpointVolumeReverted?: (payload: EndpointVolumeRevertedPayload) => void
}

export async function subscribeEngineEvents(
  cbs: EngineEventCallbacks,
): Promise<UnlistenFn[]> {
  if (!isTauriRuntime()) return []
  const unlistens: UnlistenFn[] = []
  if (cbs.onTrackChanged) {
    unlistens.push(
      await listen<{ track_id: number; index: number }>('track-changed', (e) =>
        cbs.onTrackChanged?.(e.payload),
      ),
    )
  }
  if (cbs.onStateChanged) {
    unlistens.push(
      await listen<{ state: PlayerTransportState }>('player-state', (e) =>
        cbs.onStateChanged?.(e.payload),
      ),
    )
  }
  if (cbs.onOutputError) {
    unlistens.push(
      await listen<{ message: string }>('output-error', (e) =>
        cbs.onOutputError?.(e.payload),
      ),
    )
  }
  if (cbs.onOutputIncompat) {
    unlistens.push(
      await listen<IncompatPayload>('output-incompat', (e) =>
        cbs.onOutputIncompat?.(e.payload),
      ),
    )
  }
  if (cbs.onDevicesChanged) {
    unlistens.push(
      await listen<{ default_label?: string | null }>('devices-changed', (e) =>
        cbs.onDevicesChanged?.(e.payload),
      ),
    )
  }
  if (cbs.onDeviceReconnected) {
    unlistens.push(
      await listen<ReconnectPromptDto>('device-reconnected', (e) =>
        cbs.onDeviceReconnected?.(e.payload),
      ),
    )
  }
  if (cbs.onBitPerfectChanged) {
    unlistens.push(
      await listen<BitPerfectDto>('bitperfect-changed', (e) =>
        cbs.onBitPerfectChanged?.(e.payload),
      ),
    )
  }
  if (cbs.onVolumeCapsChanged) {
    unlistens.push(
      await listen<VolumeCapsDto>('volume-caps-changed', (e) =>
        cbs.onVolumeCapsChanged?.(e.payload),
      ),
    )
  }
  if (cbs.onFormatReopened) {
    unlistens.push(
      await listen<{ gap_ms: number; device_label: string }>('format-reopened', (e) =>
        cbs.onFormatReopened?.(e.payload),
      ),
    )
  }
  if (cbs.onScanProgress) {
    unlistens.push(
      await listen<ScanProgressPayload>('scan-progress', (e) =>
        cbs.onScanProgress?.(e.payload),
      ),
    )
  }
  if (cbs.onOpenRequestsUpdated) {
    unlistens.push(
      await listen<{ source?: string; imported_ids?: number[] }>('open-requests-updated', (e) =>
        cbs.onOpenRequestsUpdated?.(e.payload),
      ),
    )
  }
  if (cbs.onLibraryCoversUpdated) {
    unlistens.push(
      await listen<LibraryCoversUpdatedPayload>('library-covers-updated', (e) =>
        cbs.onLibraryCoversUpdated?.(e.payload),
      ),
    )
  }
  if (cbs.onWindowMinimizedChanged) {
    unlistens.push(
      await listen<{ minimized: boolean }>('window-minimized-changed', (e) =>
        cbs.onWindowMinimizedChanged?.(e.payload),
      ),
    )
  }
  if (cbs.onEndpointVolumeChanged) {
    unlistens.push(
      await listen<EndpointVolumeStatusDto>('endpoint-volume-changed', (e) =>
        cbs.onEndpointVolumeChanged?.(e.payload),
      ),
    )
  }
  if (cbs.onEndpointVolumeReverted) {
    unlistens.push(
      await listen<EndpointVolumeRevertedPayload>('endpoint-volume-reverted', (e) =>
        cbs.onEndpointVolumeReverted?.(e.payload),
      ),
    )
  }
  return unlistens
}
