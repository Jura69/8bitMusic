import type { AppSettings, EndpointVolumeStatusDto, OutputDeviceDto, OutputMode } from '../api/types'
import type { ApplyModeResult } from './output-choice.svelte'
import { browserStorage, type PrefsStorage } from './ui-prefs.svelte'

export const SETUP_COMPLETED_KEY = 'bitmusic.setupCompleted'
export const STEP_CLICK_GUARD_MS = 500
export type SetupStep = 1 | 2 | 3 | 'done'
export type VolumeStepState =
  | 'checking'
  | 'ready'
  | 'mismatch'
  | 'unavailable'
  | 'fine'
  | 'shared'
  | 'asio_unpaired'
  | 'mode_skipped'

export function isDefaultOutputSettings(s: AppSettings): boolean {
  return s.backend === 'wasapi_exclusive' && s.device_id === null && (s.shared_devices ?? []).length === 0
}

export function shouldOpenOnStartup(storage: PrefsStorage | null, s: AppSettings): boolean {
  if (!storage) return false
  try {
    if (storage.getItem(SETUP_COMPLETED_KEY) !== null) return false
  } catch {
    return false
  }
  return isDefaultOutputSettings(s)
}

export function markSetupCompleted(storage: PrefsStorage | null): void {
  try {
    storage?.setItem(SETUP_COMPLETED_KEY, '1')
  } catch {
    return
  }
}

export interface VolumeStepInput {
  mode: OutputMode | null
  modeApplied: boolean
  expectedEndpointId: string | null
  status: EndpointVolumeStatusDto
  waitedOut: boolean
}

export function expectedVolumeEndpoint(
  mode: OutputMode | null,
  endpointId: string | null,
  asioDriver: string | null,
  drivers: readonly OutputDeviceDto[],
  windowsDefaultId: string | null,
): string | null {
  if (mode === 'asio') return drivers.find((d) => d.id === asioDriver)?.endpoint_id ?? null
  return endpointId ?? windowsDefaultId
}

export function volumeStepState(input: VolumeStepInput): VolumeStepState {
  const { status, expectedEndpointId } = input
  if (input.mode === 'shared') return 'shared'
  if (input.mode === 'asio' && !expectedEndpointId) return 'asio_unpaired'
  if (status.endpoint_id !== expectedEndpointId || expectedEndpointId === null) {
    if (!input.modeApplied && status.endpoint_id !== null && expectedEndpointId !== null) return 'mode_skipped'
    if (!input.waitedOut) return 'checking'
    return status.endpoint_id === null ? 'unavailable' : 'mismatch'
  }
  if (status.lock === 'locked') return 'fine'
  if (status.integrity === 'untouched' && !status.muted && (status.percent ?? 0) >= 100) return 'fine'
  return 'ready'
}

export function canLockInVolumeStep(state: VolumeStepState, status: EndpointVolumeStatusDto, expected: string | null): boolean {
  return state === 'ready' && expected !== null && status.endpoint_id === expected
}

export function shouldOfferAddFolder(catalogLoaded: boolean, folderCount: number): boolean {
  return catalogLoaded && folderCount === 0
}

export class SetupWizardStore {
  open = $state(false)
  decisionPending = $state(true)
  step = $state<SetupStep>(1)
  selectedEndpointId = $state<string | null>(null)
  selectedMode = $state<OutputMode | null>(null)
  selectedDriver = $state<string | null>(null)
  modeApplied = $state(false)
  applyError = $state<string | null>(null)
  enteredStepAt = $state(0)
  private readonly storage: PrefsStorage | null

  constructor(storage: PrefsStorage | null = browserStorage()) {
    this.storage = storage
  }

  start(): void {
    this.open = true
    this.step = 1
    this.modeApplied = false
    this.applyError = null
    this.enteredStepAt = Date.now()
  }

  private goTo(step: SetupStep): void {
    this.step = step
    this.enteredStepAt = Date.now()
  }

  next(): void {
    if (this.step === 1) this.goTo(2)
    else if (this.step === 2) this.goTo(3)
    else if (this.step === 3) this.goTo('done')
  }

  back(): void {
    if (this.step === 2) this.goTo(1)
    else if (this.step === 3) this.goTo(2)
  }

  skipMode(): void {
    this.applyError = null
    this.modeApplied = false
    this.goTo(3)
  }

  async continueFromMode(apply: () => Promise<ApplyModeResult>): Promise<boolean> {
    this.applyError = null
    const result = await apply()
    if (!result.ok) {
      this.applyError = result.error ?? ''
      return false
    }
    this.modeApplied = true
    this.goTo(3)
    return true
  }

  skipVolume(dismissConsent: () => void): void {
    dismissConsent()
    this.goTo('done')
  }

  clickGuardActive(now: number = Date.now()): boolean {
    return now - this.enteredStepAt < STEP_CLICK_GUARD_MS
  }

  finish(): void {
    markSetupCompleted(this.storage)
    this.open = false
    this.step = 1
  }
}

export const setupWizardStore = new SetupWizardStore()
