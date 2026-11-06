import { BIT_PERFECT_COPY_VI, REASON_COPY_VI } from '../api/copy/bit-perfect-copy-vi'
import { PLAYER_COPY_VI } from '../api/copy/player-copy-vi'
import {
  apiLibraryAddDroppedFolder,
  apiLibraryDismissDroppedFolder,
  apiOutputDevices,
  apiOutputSelect,
  apiOutputSetDopEnabled,
  apiPendingOpenRequests,
  apiPlayerLoad,
  apiPlayerNext,
  apiPlayerPause,
  apiPlayerPlay,
  apiPlayerPrevious,
  apiPlayerResume,
  apiPlayerSeek,
  apiPlayerSetVolume,
  apiPlayerSnapshot,
  apiPlayerStop,
  apiSubscribePlayback,
  subscribeEngineEvents,
} from '../api/commands'
import type {
  BackendChoice,
  BitPerfectDto,
  DroppedFolderPromptDto,
  DsdModeChoice,
  OutputDeviceDto,
  PlaybackTick,
  PlayerSnapshotDto,
  PlayerTransportState,
  ScanProgressPayload,
  ScanReportDto,
  TrackDto,
  VolumeCapsDto,
} from '../api/types'

const DEFAULT_BIT_PERFECT: BitPerfectDto = {
  ok: false,
  badge_label: BIT_PERFECT_COPY_VI.badgeNotOk,
  reasons_vi: [REASON_COPY_VI.NO_ACTIVE_SESSION.short],
  reason_codes: ['NO_ACTIVE_SESSION'],
  software_volume_untouched: true,
  dsp_bypassed: true,
}

const DEFAULT_VOLUME_CAPS: VolumeCapsDto = {
  locked: true,
  reason_code: 'NON_HARDWARE_BACKEND',
  label_vi: PLAYER_COPY_VI.volumeOnDac,
  min_db: null,
  max_db: null,
  step_db: null,
}

export class PlayerStore {
  state = $state<PlayerTransportState>('stopped')
  trackId = $state<number | null>(null)
  track = $state<TrackDto | null>(null)
  positionMs = $state<number>(0)
  durationMs = $state<number>(0)
  underrunsTrack = $state<number>(0)
  backend = $state<BackendChoice>('wasapi_exclusive')
  deviceId = $state<string | null>(null)
  dsdMode = $state<DsdModeChoice>('dop')
  dopEnabled = $state<boolean>(false)
  sourceLabel = $state<string | null>(null)
  specWarnings = $state<string[]>([])
  deviceLabel = $state<string | null>(null)
  bitPerfect = $state<BitPerfectDto>({ ...DEFAULT_BIT_PERFECT })
  volumeCaps = $state<VolumeCapsDto>({ ...DEFAULT_VOLUME_CAPS })
  volumeDb = $state<number>(0)
  errorBanner = $state<string | null>(null)
  devices = $state<OutputDeviceDto[]>([])
  folderPrompts = $state<DroppedFolderPromptDto[]>([])
  queueTrackIds = $state<number[]>([])
  queueIndex = $state<number | null>(null)
  isHidden = $state<boolean>(false)
  private lastHiddenTickAt = 0
  private documentHidden = false
  private windowMinimized = false

  setDocumentHidden(hidden: boolean): void {
    this.documentHidden = hidden
    this.isHidden = this.documentHidden || this.windowMinimized
  }

  setWindowMinimized(minimized: boolean): void {
    this.windowMinimized = minimized
    this.isHidden = this.documentHidden || this.windowMinimized
  }

  applySnapshot(snap: PlayerSnapshotDto): void {
    this.state = snap.state
    this.trackId = snap.track_id
    this.track = snap.track
    this.positionMs = snap.position_ms
    this.durationMs = snap.duration_ms
    this.underrunsTrack = snap.underruns_track
    this.backend = snap.backend
    this.deviceId = snap.device_id
    this.dsdMode = snap.dsd_mode
    this.dopEnabled = snap.dop_enabled
    this.sourceLabel = snap.source_label
    this.specWarnings = snap.spec_warnings
    this.deviceLabel = snap.device_label
    this.bitPerfect = snap.bit_perfect
    this.volumeCaps = snap.volume_caps
    this.volumeDb = snap.volume_db
    if (snap.last_error) {
      this.errorBanner = snap.last_error
    }
  }

  applyTick(tick: PlaybackTick, nowMs = Date.now()): void {
    if (this.isHidden && tick.state === 'playing' && nowMs - this.lastHiddenTickAt < 250) {
      return
    }
    this.lastHiddenTickAt = nowMs
    this.positionMs = tick.position_ms
    if (tick.duration_ms > 0) {
      this.durationMs = tick.duration_ms
    }
    this.state = tick.state
    this.underrunsTrack = tick.underruns_track
    if (this.bitPerfect.ok !== tick.bit_perfect_ok) {
      this.bitPerfect = {
        ...this.bitPerfect,
        ok: tick.bit_perfect_ok,
        badge_label: tick.bit_perfect_ok ? BIT_PERFECT_COPY_VI.badgeOk : BIT_PERFECT_COPY_VI.badgeNotOk,
      }
    }
  }

  async refreshSnapshot(): Promise<void> {
    try {
      const snap = await apiPlayerSnapshot()
      if (snap) this.applySnapshot(snap)
    } catch (err) {
      this.errorBanner = String(err)
    }
  }

  async pullPendingOpenRequests(onLibraryChanged?: () => void): Promise<void> {
    try {
      const pending = await apiPendingOpenRequests()
      this.folderPrompts = pending.folder_prompts
      if (pending.restored_queue_ids.length > 0) {
        this.queueTrackIds = pending.restored_queue_ids
        this.queueIndex = pending.restored_index
      }
      if (pending.notices.length > 0) {
        this.errorBanner = pending.notices.join(' • ')
      }
      await this.refreshSnapshot()
    } catch (err) {
      this.errorBanner = String(err)
    } finally {
      onLibraryChanged?.()
    }
  }

  async confirmDroppedFolder(
    token: number,
    onLibraryChanged?: () => void,
  ): Promise<ScanReportDto | null> {
    try {
      this.errorBanner = null
      const report = await apiLibraryAddDroppedFolder(token)
      this.folderPrompts = this.folderPrompts.filter((p) => p.token !== token)
      onLibraryChanged?.()
      return report
    } catch (err) {
      this.folderPrompts = this.folderPrompts.filter((p) => p.token !== token)
      this.errorBanner = String(err)
      return null
    }
  }

  async dismissDroppedFolder(token: number): Promise<void> {
    this.folderPrompts = this.folderPrompts.filter((p) => p.token !== token)
    try {
      await apiLibraryDismissDroppedFolder(token)
    } catch {
      return
    }
  }

  async init(
    onScanProgress?: (p: ScanProgressPayload) => void,
    onLibraryChanged?: () => void,
    onLibraryCoversUpdated?: () => void,
  ): Promise<void> {
    await subscribeEngineEvents({
      onLibraryCoversUpdated: () => {
        void this.refreshSnapshot()
        onLibraryCoversUpdated?.()
      },
    })
    await this.pullPendingOpenRequests(onLibraryChanged)
    await this.loadDevices(this.backend)
    await apiSubscribePlayback((tick) => this.applyTick(tick))
    await subscribeEngineEvents({
      onTrackChanged: ({ index }) => {
        this.queueIndex = index
        void this.refreshSnapshot()
      },
      onStateChanged: ({ state }) => {
        this.state = state
        void this.refreshSnapshot()
      },
      onOutputError: ({ message }) => {
        this.state = 'error'
        this.errorBanner = message
      },
      onBitPerfectChanged: (bp) => {
        this.bitPerfect = bp
      },
      onVolumeCapsChanged: (caps) => {
        this.volumeCaps = caps
      },
      onFormatReopened: ({ device_label }) => {
        this.deviceLabel = device_label
      },
      onScanProgress,
      onWindowMinimizedChanged: ({ minimized }) => this.setWindowMinimized(minimized),
      onOpenRequestsUpdated: () => {
        void this.pullPendingOpenRequests(onLibraryChanged)
      },
    })
  }

  async loadAndPlay(trackIds: number[], startIndex = 0): Promise<void> {
    if (trackIds.length === 0) return
    try {
      this.errorBanner = null
      this.queueTrackIds = [...trackIds]
      this.queueIndex = startIndex
      await apiPlayerLoad(trackIds, startIndex)
      await apiPlayerPlay()
      await this.refreshSnapshot()
    } catch (err) {
      this.errorBanner = String(err)
    }
  }

  async togglePlayPause(): Promise<void> {
    try {
      this.errorBanner = null
      if (this.state === 'playing') {
        await apiPlayerPause()
      } else if (this.state === 'paused') {
        await apiPlayerResume()
      } else {
        await apiPlayerPlay()
      }
      await this.refreshSnapshot()
    } catch (err) {
      this.errorBanner = String(err)
    }
  }

  async stop(): Promise<void> {
    try {
      await apiPlayerStop()
      await this.refreshSnapshot()
    } catch (err) {
      this.errorBanner = String(err)
    }
  }

  async next(): Promise<void> {
    try {
      await apiPlayerNext()
      await this.refreshSnapshot()
    } catch (err) {
      this.errorBanner = String(err)
    }
  }

  async previous(): Promise<void> {
    try {
      await apiPlayerPrevious()
      await this.refreshSnapshot()
    } catch (err) {
      this.errorBanner = String(err)
    }
  }

  async seek(ms: number): Promise<void> {
    const clamped = Math.max(0, Math.min(Math.round(ms), this.durationMs || 0))
    try {
      this.positionMs = clamped
      await apiPlayerSeek(clamped)
    } catch (err) {
      this.errorBanner = String(err)
    }
  }

  async seekRelative(deltaMs: number): Promise<void> {
    await this.seek(this.positionMs + deltaMs)
  }

  async setVolume(db: number): Promise<void> {
    try {
      await apiPlayerSetVolume(db)
      this.volumeDb = db
    } catch (err) {
      this.errorBanner = String(err)
    }
  }

  async loadDevices(backend: BackendChoice): Promise<void> {
    try {
      this.devices = await apiOutputDevices(backend)
    } catch (err) {
      this.errorBanner = String(err)
    }
  }

  async selectOutput(
    backend: BackendChoice,
    deviceId: string | null,
    dsdMode: DsdModeChoice,
  ): Promise<boolean> {
    try {
      this.errorBanner = null
      await this.loadDevices(backend)
      await apiOutputSelect(backend, deviceId, dsdMode)
      await this.loadDevices(backend)
      await this.refreshSnapshot()
      return true
    } catch (err) {
      this.errorBanner = String(err)
      return false
    }
  }

  async setDopEnabled(deviceId: string, enabled: boolean): Promise<void> {
    try {
      this.errorBanner = null
      await apiOutputSetDopEnabled(deviceId, enabled)
      await this.loadDevices(this.backend)
      await this.refreshSnapshot()
    } catch (err) {
      this.errorBanner = String(err)
    }
  }

  clearError(): void {
    this.errorBanner = null
  }
}

export const playerStore = new PlayerStore()
