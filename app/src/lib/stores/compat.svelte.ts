import {
  apiOutputApplyCompatAction,
  apiOutputSettings,
  apiPlayerPlay,
  apiPlayerSnapshot,
  subscribeEngineEvents,
} from '../api/commands'
import { BIT_PERFECT_COPY_VI, reasonCopy, type ResolvedReasonCopy } from '../api/copy/bit-perfect-copy-vi'
import { OUTPUT_MODE_COPY_VI } from '../api/copy/output-mode-copy-vi'
import { SHELL_COPY_VI } from '../api/copy/player-copy-vi'
import { shortDeviceName } from '../api/app-nav-logic'
import { COMPAT_ACTION_LABELS_VI, INCOMPAT_DIALOG_COPY_VI, incompatCopy } from '../api/copy/incompat-copy-vi'
import type {
  AppSettings,
  BackendChoice,
  BitPerfectDto,
  CompatAction,
  EffectiveBackendKind,
  IncompatPayload,
  OutputMode,
  PlayerSnapshotDto,
  ReconnectPromptDto,
} from '../api/types'
import { libraryStore } from './library.svelte'
import { uiPrefsStore } from './ui-prefs.svelte'
import { playerStore } from './player.svelte'

export function actionLabelVi(action: CompatAction): string {
  return COMPAT_ACTION_LABELS_VI[action] ?? action
}

export function isModeSwitchAction(action: CompatAction): boolean {
  return action === 'use_shared' || action === 'use_exclusive'
}

export interface IncompatActionButtonVm {
  action: CompatAction
  labelVi: string
  isPrimary: boolean
}

export interface IncompatDialogViewModel {
  title: string
  messageVi: string
  infoVi: string | null
  showDetails: boolean
  detailLines: string[]
  showVolumeWarning: boolean
  volumeWarningVi: string
  actionButtons: IncompatActionButtonVm[]
}

export function buildIncompatDialogViewModel(payload: IncompatPayload): IncompatDialogViewModel {
  const detailLines = Array.isArray(payload.details)
    ? payload.details.filter((line) => line.trim().length > 0)
    : []
  const hasModeSwitch = payload.actions.some(isModeSwitchAction)
  const volumeWarningVi = (payload.volume_warning_vi ?? '').trim()
  const copy = incompatCopy(payload.kind)
  return {
    title: copy?.title ?? INCOMPAT_DIALOG_COPY_VI.fallbackTitle,
    messageVi: !copy || copy.shortFromMessage ? payload.message_vi : (copy.short ?? ''),
    infoVi: copy?.info ?? null,
    showDetails: detailLines.length > 0,
    detailLines,
    showVolumeWarning: hasModeSwitch && volumeWarningVi.length > 0,
    volumeWarningVi,
    actionButtons: payload.actions.map((action) => ({
      action,
      labelVi: actionLabelVi(action),
      isPrimary: action === 'retry' || isModeSwitchAction(action),
    })),
  }
}

export interface BitPerfectBadgeModel {
  isIdle: boolean
  isSharedSession: boolean
  badgeText: string
  headerText: string
  variant: 'idle' | 'ok' | 'warn'
  reasons: ResolvedReasonCopy[]
}

export function badgeReasons(status: BitPerfectDto): ResolvedReasonCopy[] {
  const codes = status.reason_codes ?? []
  const texts = status.reasons_vi ?? []
  if (codes.length === 0) return texts.map((t) => reasonCopy(t, t))
  return codes.map((code, i) => reasonCopy(code, texts[i]))
}

export function buildBitPerfectBadgeModel(
  status: BitPerfectDto,
  effectiveBackend: EffectiveBackendKind,
): BitPerfectBadgeModel {
  const copy = BIT_PERFECT_COPY_VI
  const isIdle = !status.ok && (status.reason_codes ?? []).includes('NO_ACTIVE_SESSION')
  const isSharedSession = !isIdle && !status.ok && effectiveBackend === 'wasapi_shared'
  const badgeText = isIdle ? copy.badgeIdle : status.ok ? copy.badgeOk : copy.badgeNotOk
  const headerText = isIdle ? copy.headerIdle : status.ok ? copy.headerOk : copy.headerNotOk
  const variant = isIdle ? 'idle' : status.ok ? 'ok' : 'warn'
  const reasons = isIdle || status.ok ? [] : badgeReasons(status)
  return { isIdle, isSharedSession, badgeText, headerText, variant, reasons }
}

export interface DeviceBadgeModel {
  deviceText: string
  modeText: string
  isShared: boolean
  ariaLabel: string
}

export function currentOutputMode(backend: BackendChoice, effectiveBackend: EffectiveBackendKind): OutputMode {
  if (effectiveBackend === 'wasapi_shared') return 'shared'
  if (backend === 'asio' || effectiveBackend === 'asio') return 'asio'
  return 'exclusive'
}

export function formatDeviceBadge(
  deviceLabel: string | null,
  backend: BackendChoice,
  effectiveBackend: EffectiveBackendKind,
): DeviceBadgeModel {
  const mode = currentOutputMode(backend, effectiveBackend)
  const deviceText = shortDeviceName(deviceLabel) ?? SHELL_COPY_VI.noDevice
  const modeText = OUTPUT_MODE_COPY_VI[mode].badge
  return {
    deviceText,
    modeText,
    isShared: mode === 'shared',
    ariaLabel: SHELL_COPY_VI.deviceBadgeAria(deviceText, modeText),
  }
}

export class CompatStore {
  effectiveBackend = $state<EffectiveBackendKind>('wasapi_exclusive')
  effectiveDeviceId = $state<string | null>(null)
  sharedDevices = $state<string[]>([])
  activeIncompat = $state<IncompatPayload | null>(null)
  reconnectPrompt = $state<ReconnectPromptDto | null>(null)
  defaultDeviceLabel = $state<string | null>(null)
  busyAction = $state<CompatAction | null>(null)

  syncFromSnapshot(snap: PlayerSnapshotDto | null): void {
    if (!snap) return
    const effDev = snap.effective_device_id !== undefined ? snap.effective_device_id : snap.device_id
    this.effectiveDeviceId = effDev ?? null
    if (snap.effective_backend) {
      this.effectiveBackend = snap.effective_backend
    } else if (snap.backend === 'wasapi_exclusive') {
      const isShared = Boolean(
        effDev && (snap.shared_devices ?? this.sharedDevices).includes(effDev),
      )
      this.effectiveBackend = isShared ? 'wasapi_shared' : 'wasapi_exclusive'
    } else {
      this.effectiveBackend = snap.backend
    }
    if (snap.shared_devices) {
      this.sharedDevices = [...snap.shared_devices]
    }
    if (snap.last_incompat !== undefined) {
      this.activeIncompat = snap.last_incompat
    }
    if (snap.reconnect_prompt !== undefined) {
      this.reconnectPrompt = snap.reconnect_prompt
    }
  }

  syncFromSettings(settings: AppSettings, currentDeviceId: string | null): void {
    const shared = settings.shared_devices ?? []
    this.sharedDevices = [...shared]
    const lookupId = settings.device_id ?? currentDeviceId ?? this.effectiveDeviceId
    this.effectiveDeviceId = lookupId ?? null
    if (settings.backend === 'wasapi_exclusive') {
      this.effectiveBackend =
        lookupId && shared.includes(lookupId) ? 'wasapi_shared' : 'wasapi_exclusive'
    } else {
      this.effectiveBackend = settings.backend
    }
  }

  isSharedForDevice(deviceId: string | null | undefined): boolean {
    if (!deviceId) return false
    return this.sharedDevices.includes(deviceId)
  }

  async refreshCompatState(): Promise<void> {
    try {
      const [snap, settings] = await Promise.all([apiPlayerSnapshot(), apiOutputSettings()])
      if (snap) {
        playerStore.applySnapshot(snap)
        this.syncFromSnapshot(snap)
      } else {
        this.syncFromSettings(settings, playerStore.deviceId)
      }
    } catch {
      return
    }
  }

  async init(): Promise<void> {
    await this.refreshCompatState()
    await subscribeEngineEvents({
      onOutputIncompat: (payload) => {
        this.activeIncompat = payload
      },
      onOutputError: () => {
        void this.refreshCompatState()
      },
      onStateChanged: () => {
        void this.refreshCompatState()
      },
      onDevicesChanged: ({ default_label }) => {
        if (default_label !== undefined) {
          this.defaultDeviceLabel = default_label
        }
        void playerStore.loadDevices(playerStore.backend)
      },
      onDeviceReconnected: (prompt) => {
        this.reconnectPrompt = prompt
        void playerStore.loadDevices(playerStore.backend)
      },
    })
  }

  dismissIncompat(): void {
    this.activeIncompat = null
  }

  dismissReconnectPrompt(): void {
    this.reconnectPrompt = null
  }

  async acceptReconnectPrompt(): Promise<void> {
    const prompt = this.reconnectPrompt
    this.reconnectPrompt = null
    if (!prompt) return
    try {
      this.activeIncompat = null
      playerStore.clearError()
      await apiPlayerPlay()
      await this.refreshCompatState()
    } catch (err) {
      playerStore.errorBanner = String(err)
      await this.refreshCompatState()
    }
  }

  async applyAction(action: CompatAction, deviceId?: string | null): Promise<boolean> {
    const targetDevice =
      deviceId !== undefined
        ? deviceId
        : (this.activeIncompat?.device_id ?? playerStore.deviceId ?? this.effectiveDeviceId)
    this.busyAction = action
    try {
      playerStore.clearError()
      const updated = await apiOutputApplyCompatAction(action, targetDevice ?? null)
      this.activeIncompat = null
      this.syncFromSettings(updated, targetDevice ?? playerStore.deviceId)
      if (action === 'choose_device') {
        uiPrefsStore.settingsTab = 'audio'
        libraryStore.activeView = 'settings'
      }
      await playerStore.loadDevices(playerStore.backend)
      await this.refreshCompatState()
      return true
    } catch (err) {
      playerStore.errorBanner = String(err)
      await this.refreshCompatState()
      return false
    } finally {
      this.busyAction = null
    }
  }

  async setSharedForDevice(deviceId: string, enabled: boolean): Promise<boolean> {
    return this.applyAction(enabled ? 'use_shared' : 'use_exclusive', deviceId)
  }
}

export const compatStore = new CompatStore()
