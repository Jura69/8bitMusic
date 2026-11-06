import { apiOutputDevices, apiOutputSettings } from '../api/commands'
import { OUTPUT_MODE_UI_COPY_VI } from '../api/copy/output-mode-copy-vi'
import type { AppSettings, EndpointChoiceDto, OutputDeviceDto, OutputMode } from '../api/types'
import { compatStore } from './compat.svelte'
import { endpointVolumeStore } from './endpoint-volume.svelte'
import { playerStore } from './player.svelte'

export interface OutputChoice {
  mode: OutputMode
  endpointId: string | null
  asioDriver: string | null
}

export interface ApplyModeResult {
  ok: boolean
  error?: string
}

export function asioCandidatesFor(
  endpointId: string | null,
  drivers: readonly OutputDeviceDto[],
): OutputDeviceDto[] {
  if (!endpointId) return []
  return drivers.filter((d) => !d.is_wrapper && d.endpoint_id === endpointId)
}

export function recommendMode(endpointId: string | null, drivers: readonly OutputDeviceDto[]): 'asio' | 'exclusive' {
  return asioCandidatesFor(endpointId, drivers).length === 1 ? 'asio' : 'exclusive'
}

export interface ModeContext {
  resolvedEndpointId: string | null
  candidates: OutputDeviceDto[]
  driverOptions: OutputDeviceDto[]
  recommended: 'asio' | 'exclusive'
}

export function resolveModeContext(
  endpointId: string | null,
  drivers: readonly OutputDeviceDto[],
  windowsDefaultId: string | null,
): ModeContext {
  const resolvedEndpointId = endpointId ?? windowsDefaultId
  const candidates = asioCandidatesFor(resolvedEndpointId, drivers)
  return {
    resolvedEndpointId,
    candidates,
    driverOptions: candidates.length === 1 ? candidates : [...drivers],
    recommended: candidates.length === 1 ? 'asio' : 'exclusive',
  }
}

export function shouldShowBypassSafety(tentative: OutputMode | null, current: OutputMode | null): boolean {
  const mode = tentative ?? current
  return mode === 'asio' || mode === 'exclusive'
}

export function pickAsioDriver(
  chosen: string | null,
  candidates: readonly OutputDeviceDto[],
  current: string | null,
  options: readonly OutputDeviceDto[],
): string | null {
  if (chosen) return chosen
  if (candidates.length > 0) return candidates.find((c) => c.id === current)?.id ?? candidates[0].id
  return current ?? options[0]?.id ?? null
}

export function currentChoiceFromSettings(s: AppSettings, effectiveDeviceId: string | null): OutputChoice {
  if (s.backend === 'asio') return { mode: 'asio', endpointId: null, asioDriver: s.device_id }
  const target = s.device_id ?? effectiveDeviceId
  const shared = target !== null && (s.shared_devices ?? []).includes(target)
  return { mode: shared ? 'shared' : 'exclusive', endpointId: s.device_id, asioDriver: null }
}

export function isNoopChoice(current: OutputChoice, choice: OutputChoice): boolean {
  if (current.mode !== choice.mode) return false
  if (choice.mode === 'asio') return current.asioDriver === choice.asioDriver
  return current.endpointId === choice.endpointId
}

const PAIR_IGNORED_TOKENS: readonly string[] = ['asio', 'driver', 'usb', 'speakers', 'headphones', 'loa']

function pairTokens(name: string): string[] {
  return name
    .toLowerCase()
    .split(/[^a-z0-9]+/)
    .filter((t) => t.length > 1 && !PAIR_IGNORED_TOKENS.includes(t))
}

export function pairNameLooksRelated(driverName: string, endpointName: string): boolean {
  const wanted = pairTokens(driverName)
  const have = pairTokens(endpointName)
  return wanted.length > 0 && wanted.every((t) => have.includes(t))
}

function failure(detail?: string | null): ApplyModeResult {
  const extra = (detail ?? '').trim()
  return { ok: false, error: extra || OUTPUT_MODE_UI_COPY_VI.applyFailed }
}

export class OutputChoiceStore {
  endpoints = $state<EndpointChoiceDto[]>([])
  asioDrivers = $state<OutputDeviceDto[]>([])
  loading = $state(false)
  loadError = $state<string | null>(null)
  applying = $state(false)

  async loadAll(): Promise<void> {
    this.loading = true
    this.loadError = null
    try {
      await endpointVolumeStore.loadChoices()
      this.endpoints = [...endpointVolumeStore.choices]
      this.asioDrivers = await apiOutputDevices('asio')
    } catch (err) {
      this.loadError = String(err)
    } finally {
      this.loading = false
    }
  }

  async currentChoice(): Promise<OutputChoice> {
    const settings = await apiOutputSettings()
    return currentChoiceFromSettings(settings, compatStore.effectiveDeviceId)
  }

  async applyMode(endpointId: string | null, mode: OutputMode, asioDriver?: string | null): Promise<ApplyModeResult> {
    if (this.applying) return failure()
    this.applying = true
    try {
      const settings = await apiOutputSettings()
      const choice: OutputChoice = { mode, endpointId, asioDriver: asioDriver ?? null }
      if (isNoopChoice(currentChoiceFromSettings(settings, compatStore.effectiveDeviceId), choice)) {
        return { ok: true }
      }
      return mode === 'asio'
        ? await this.applyAsio(choice.asioDriver, settings)
        : await this.applyWasapi(endpointId, mode === 'shared', settings)
    } catch (err) {
      return failure(String(err))
    } finally {
      this.applying = false
    }
  }

  private async applyAsio(driver: string | null, settings: AppSettings): Promise<ApplyModeResult> {
    if (!driver) return failure()
    if (!(await playerStore.selectOutput('asio', driver, settings.dsd_mode))) {
      return failure(playerStore.errorBanner)
    }
    await compatStore.refreshCompatState()
    const after = await apiOutputSettings()
    return after.backend === 'asio' && after.device_id === driver ? { ok: true } : failure()
  }

  private async applyWasapi(
    endpointId: string | null,
    wantShared: boolean,
    settings: AppSettings,
  ): Promise<ApplyModeResult> {
    if (!(await playerStore.selectOutput('wasapi_exclusive', endpointId, settings.dsd_mode))) {
      return failure(playerStore.errorBanner)
    }
    await compatStore.refreshCompatState()
    const target = endpointId ?? compatStore.effectiveDeviceId
    if (!target) return failure()
    if (compatStore.isSharedForDevice(target) !== wantShared) {
      if (!(await compatStore.setSharedForDevice(target, wantShared))) {
        return failure(playerStore.errorBanner)
      }
    }
    const after = await apiOutputSettings()
    const sharedNow = (after.shared_devices ?? []).includes(target)
    const matches = after.backend === 'wasapi_exclusive' && after.device_id === endpointId && sharedNow === wantShared
    return matches ? { ok: true } : failure()
  }
}

export const outputChoiceStore = new OutputChoiceStore()
