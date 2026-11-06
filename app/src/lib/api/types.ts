export type BackendChoice = 'wasapi_exclusive' | 'asio' | 'null'
export type EffectiveBackendKind = 'wasapi_exclusive' | 'wasapi_shared' | 'asio' | 'null' | 'file'
export type DsdModeChoice = 'dop' | 'native'
export type PlayerTransportState = 'stopped' | 'playing' | 'paused' | 'error'
export type ActiveView =
  | 'tracks'
  | 'albums'
  | 'album_detail'
  | 'artists'
  | 'artist_detail'
  | 'playlist'
  | 'now_playing'
  | 'settings'

export type IncompatKind =
  | 'format_unsupported'
  | 'exclusive_disabled'
  | 'device_busy'
  | 'device_lost'
  | 'driver_error'
  | 'events_not_firing'
  | 'asio_float_only'
  | 'dsd_requires_exclusive'

export type EngineReasonCode =
  | 'NO_ACTIVE_SESSION'
  | 'NON_EXCLUSIVE_BACKEND'
  | 'LOSSY_TRANSPORT'
  | 'UNVERIFIED_ASIO_WRAPPER'
  | 'LOSSY_SOURCE'
  | 'FLOAT_SOURCE'
  | 'FORMAT_MISMATCH'
  | 'UNDERRUN'
  | 'SILENCE_INSIDE_DATA'
  | 'WRITE_FAILURES'
  | 'PADDING_VIOLATION'
  | 'DOP_MARKER_VIOLATION'
  | 'ENDPOINT_VOLUME_ALTERED'
  | 'ENDPOINT_VOLUME_UNVERIFIED'

export type ReasonCode = EngineReasonCode | 'SOFTWARE_VOLUME_MODIFIED' | 'DSP_ACTIVE'

export type OutputMode = 'asio' | 'exclusive' | 'shared'

export type CompatAction =
  | 'use_shared'
  | 'use_exclusive'
  | 'retry'
  | 'skip_track'
  | 'choose_device'
  | 'open_sound_settings'

export interface IncompatPayload {
  kind: IncompatKind
  message_vi: string
  details: string[]
  actions: CompatAction[]
  device_id: string | null
  volume_warning_vi: string
}

export interface ReconnectPromptDto {
  device_id: string
  device_name: string
  label_vi: string
}

export interface DroppedFolderPromptDto {
  token: number
  display_name: string
  expires_in_ms: number
}

export interface PendingOpenRequestsDto {
  folder_prompts: DroppedFolderPromptDto[]
  notices: string[]
  restored_queue_ids: number[]
  restored_index: number | null
  restored_position_ms: number
}

export interface AppSettings {
  backend: BackendChoice
  device_id: string | null
  dsd_mode: DsdModeChoice
  dop_enabled_devices: string[]
  dop_disabled_devices?: string[]
  shared_devices?: string[]
}
export type EndpointVolumeIntegrity =
  | 'not_monitored'
  | 'not_applicable'
  | 'untouched'
  | 'unverified'
  | 'altered'
export type EndpointVolumeLock = 'locked' | 'unlocked' | 'unset'
export interface EndpointVolumeStatusDto {
  endpoint_id: string | null
  name: string | null
  percent: number | null
  muted: boolean
  integrity: EndpointVolumeIntegrity
  lock: EndpointVolumeLock
  consent_required: boolean
}
export interface EndpointChoiceDto {
  id: string
  name: string
}
export interface EndpointVolumeRevertedPayload {
  name: string | null
  previous_percent: number
  previous_muted: boolean
}
export interface PlaybackTick {
  position_ms: number
  duration_ms: number
  state: PlayerTransportState
  underruns_track: number
  bit_perfect_ok: boolean
}
export interface ScanProgressPayload {
  processed: number
  total: number
}
export interface LibraryCoversUpdatedPayload {
  updated: number
}
export interface ScanReportDto {
  total_files_seen: number
  tags_read_count: number
  skipped_unchanged_count: number
  quarantined_count: number
  missing_marked_count: number
  relinked_playlist_items: number
}
export interface BitPerfectDto {
  ok: boolean
  badge_label: string
  reasons_vi: string[]
  reason_codes: string[]
  software_volume_untouched: boolean
  dsp_bypassed: boolean
}
export interface VolumeCapsDto {
  locked: boolean
  reason_code: string | null
  label_vi: string
  min_db: number | null
  max_db: number | null
  step_db: number | null
}
export interface TrackDto {
  id: number
  folder_id: number | null
  title: string
  artist: string
  album: string
  album_artist: string
  track_no: number | null
  disc_no: number | null
  year: number | null
  genre: string | null
  duration_ms: number
  sample_rate: number
  bit_depth: number | null
  effective_bits: number | null
  spec_mismatch: boolean
  channels: number
  codec: string
  dsd_rate: number | null
  lossless: boolean
  missing: boolean
  format_label: string
  cover_id?: string | null
  dominant_color?: string | null
}
export interface TrackFilterDto {
  album_artist?: string | null
  album?: string | null
  artist?: string | null
}
export interface TracksPageDto {
  total: number
  offset: number
  limit: number
  items: TrackDto[]
}
export interface FolderDto {
  id: number
  display_path: string
}
export interface QuarantinedTrackDto {
  id: number
  file_name: string
  folder_id: number | null
  size: number
}
export interface AlbumDto {
  album_artist: string
  album: string
  year: number | null
  track_count: number
  cover_id?: string | null
  dominant_color?: string | null
  latest_track_id?: number
  has_dsd?: boolean
  all_lossy?: boolean
  hi_res?: boolean
}
export interface ArtistDto {
  artist: string
  album_count: number
  track_count: number
  cover_id?: string | null
  dominant_color?: string | null
}
export interface PlaylistDto {
  id: number
  name: string
  created_at: number
  updated_at: number
}
export interface PlaylistItemDto {
  item_id: number
  playlist_id: number
  position: number
  track_id: number | null
  title: string
  artist: string
  album: string
  duration_ms: number
  missing: boolean
}
export interface OutputDeviceDto {
  id: string
  name: string
  backend: BackendChoice
  is_default: boolean
  dll_path: string | null
  dop_enabled: boolean
  is_known_dop: boolean
  is_wrapper?: boolean
  endpoint_id?: string | null
}
export interface PlayerSnapshotDto {
  state: PlayerTransportState
  track_id: number | null
  position_ms: number
  duration_ms: number
  underruns_track: number
  backend: BackendChoice
  effective_backend?: EffectiveBackendKind
  effective_device_id?: string | null
  device_id: string | null
  dsd_mode: DsdModeChoice
  dop_enabled: boolean
  shared_devices?: string[]
  track: TrackDto | null
  source_label: string | null
  spec_warnings: string[]
  device_label: string | null
  bit_perfect: BitPerfectDto
  volume_caps: VolumeCapsDto
  volume_db: number
  last_error: string | null
  last_incompat?: IncompatPayload | null
  reconnect_prompt?: ReconnectPromptDto | null
}

export function formatDurationMs(ms: number): string {
  if (!Number.isFinite(ms) || ms <= 0) return '00:00'
  const totalSec = Math.floor(ms / 1000)
  return `${String(Math.floor(totalSec / 60)).padStart(2, '0')}:${String(totalSec % 60).padStart(2, '0')}`
}

export function formatStoppedAtVi(ms: number): string {
  if (!Number.isFinite(ms) || ms <= 0) return 'Đã dừng tại 0:00'
  const totalSec = Math.floor(ms / 1000)
  return `Đã dừng tại ${Math.floor(totalSec / 60)}:${String(totalSec % 60).padStart(2, '0')}`
}

export function formatRateKhz(rateHz: number): string {
  if (!Number.isFinite(rateHz) || rateHz <= 0) return '0'
  if (rateHz % 1000 === 0) return String(rateHz / 1000)
  return (rateHz / 1000).toFixed(rateHz % 100 === 0 ? 1 : 2)
}

export function formatDsdTier(dsdRateHz: number): string {
  if (dsdRateHz === 2_822_400 || dsdRateHz === 3_072_000) return 'DSD64'
  if (dsdRateHz === 5_644_800 || dsdRateHz === 6_144_000) return 'DSD128'
  if (dsdRateHz === 11_289_600 || dsdRateHz === 12_288_000) return 'DSD256'
  if (dsdRateHz === 22_579_200 || dsdRateHz === 24_576_000) return 'DSD512'
  return `DSD (${dsdRateHz} Hz)`
}

export function formatMeasuredTrackSpec(
  track: Pick<
    TrackDto,
    'codec' | 'sample_rate' | 'bit_depth' | 'effective_bits' | 'dsd_rate' | 'lossless'
  >,
): string {
  const codec = track.codec.trim() || 'PCM'
  if (track.dsd_rate !== null && track.dsd_rate > 0) return `${codec} ${formatDsdTier(track.dsd_rate)}`
  const rateStr = formatRateKhz(track.sample_rate)
  if (track.bit_depth !== null) {
    if (track.effective_bits !== null && track.effective_bits < track.bit_depth) {
      return `${codec} ${track.bit_depth}/${rateStr} (thực tế ${track.effective_bits}-bit)`
    }
    return `${codec} ${track.bit_depth}/${rateStr}`
  }
  return `${codec} ${rateStr} kHz (Lossy)`
}

export function formatSignalChain(sourceLabel: string | null, deviceLabel: string | null): string {
  if (!sourceLabel && !deviceLabel) return 'Chưa phát'
  if (sourceLabel && deviceLabel) return `${sourceLabel} → ${deviceLabel}`
  return sourceLabel ?? deviceLabel ?? 'Chưa phát'
}
export { buildSignalPathNodes, reasonCodeToNodeId, type SignalNodeId, type SignalNodeStatus, type SignalPathInput, type SignalPathNode } from './signal-path-model'
