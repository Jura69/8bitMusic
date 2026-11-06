import { describe, expect, it, vi } from 'vitest'
import type { AppSettings, EndpointVolumeStatusDto, OutputDeviceDto } from '../api/types'
import {
  SETUP_COMPLETED_KEY,
  SetupWizardStore,
  canLockInVolumeStep,
  expectedVolumeEndpoint,
  shouldOfferAddFolder,
  shouldOpenOnStartup,
  volumeStepState,
} from '../stores/setup-wizard.svelte'
import type { PrefsStorage } from '../stores/ui-prefs.svelte'

const XI1 = '{xi1}'
const LAPTOP = '{laptop}'

function memoryStorage(initial: Record<string, string> = {}): PrefsStorage & { data: Record<string, string> } {
  const data = { ...initial }
  return {
    data,
    getItem: (k) => data[k] ?? null,
    setItem: (k, v) => {
      data[k] = v
    },
  }
}

const throwingStorage: PrefsStorage = {
  getItem: () => {
    throw new Error('blocked')
  },
  setItem: () => {
    throw new Error('blocked')
  },
}

function settings(over: Partial<AppSettings> = {}): AppSettings {
  return { backend: 'wasapi_exclusive', device_id: null, dsd_mode: 'dop', dop_enabled_devices: [], shared_devices: [], ...over }
}

function status(over: Partial<EndpointVolumeStatusDto> = {}): EndpointVolumeStatusDto {
  return {
    endpoint_id: XI1,
    name: 'Speakers (ONIX XI1)',
    percent: 40,
    muted: false,
    integrity: 'altered',
    lock: 'unset',
    consent_required: true,
    ...over,
  }
}

describe('Opening the setup on startup', () => {
  it('opens only without the flag and with default output settings', () => {
    expect(shouldOpenOnStartup(memoryStorage(), settings())).toBe(true)
    expect(shouldOpenOnStartup(memoryStorage({ [SETUP_COMPLETED_KEY]: '1' }), settings())).toBe(false)
    expect(shouldOpenOnStartup(memoryStorage(), settings({ device_id: XI1 }))).toBe(false)
    expect(shouldOpenOnStartup(memoryStorage(), settings({ backend: 'asio' }))).toBe(false)
    expect(shouldOpenOnStartup(memoryStorage(), settings({ shared_devices: [XI1] }))).toBe(false)
  })

  it('does not open and does not crash when storage throws or is missing', () => {
    expect(shouldOpenOnStartup(throwingStorage, settings())).toBe(false)
    expect(shouldOpenOnStartup(null, settings())).toBe(false)
    expect(() => new SetupWizardStore(throwingStorage).finish()).not.toThrow()
  })
})

describe('Step 2 — mode', () => {
  it('skipping never applies a mode', () => {
    const wiz = new SetupWizardStore(memoryStorage())
    wiz.start()
    wiz.next()
    const apply = vi.fn()
    wiz.skipMode()
    expect(apply).not.toHaveBeenCalled()
    expect(wiz.step).toBe(3)
    expect(wiz.modeApplied).toBe(false)
  })

  it('continue applies exactly once and moves on when it works', async () => {
    const wiz = new SetupWizardStore(memoryStorage())
    wiz.start()
    wiz.next()
    const apply = vi.fn().mockResolvedValue({ ok: true })
    expect(await wiz.continueFromMode(apply)).toBe(true)
    expect(apply).toHaveBeenCalledTimes(1)
    expect(wiz.step).toBe(3)
    expect(wiz.modeApplied).toBe(true)
  })

  it('stays on step 2 and writes no flag when applying fails', async () => {
    const storage = memoryStorage()
    const wiz = new SetupWizardStore(storage)
    wiz.start()
    wiz.next()
    await wiz.continueFromMode(async () => ({ ok: false, error: 'Driver âm thanh báo lỗi.' }))
    expect(wiz.step).toBe(2)
    expect(wiz.applyError).toBe('Driver âm thanh báo lỗi.')
    expect(storage.data[SETUP_COMPLETED_KEY]).toBeUndefined()
  })
})

describe('Step 3 — Windows volume', () => {
  it('never allows locking while the status belongs to another endpoint', () => {
    const other = status({ endpoint_id: LAPTOP, name: 'Speakers (Realtek)' })
    const base = { mode: 'exclusive' as const, modeApplied: true, expectedEndpointId: XI1, status: other }
    expect(volumeStepState({ ...base, waitedOut: false })).toBe('checking')
    const late = volumeStepState({ ...base, waitedOut: true })
    expect(late).toBe('mismatch')
    expect(canLockInVolumeStep(late, other, XI1)).toBe(false)
  })

  it('says the Windows volume could not be read instead of naming an empty device', () => {
    const unread = status({ endpoint_id: null, name: null, integrity: 'unverified' })
    const base = { mode: 'exclusive' as const, modeApplied: false, expectedEndpointId: LAPTOP, status: unread }
    expect(volumeStepState({ ...base, waitedOut: false })).toBe('checking')
    expect(volumeStepState({ ...base, waitedOut: true })).toBe('unavailable')
  })

  it('allows locking only the matching endpoint below 100%', () => {
    const s = status()
    const state = volumeStepState({ mode: 'asio', modeApplied: true, expectedEndpointId: XI1, status: s, waitedOut: false })
    expect(state).toBe('ready')
    expect(canLockInVolumeStep(state, s, XI1)).toBe(true)
    expect(canLockInVolumeStep(state, status({ endpoint_id: LAPTOP }), XI1)).toBe(false)
  })

  it('reports fine, shared, unpaired ASIO and a skipped mode step', () => {
    const fine = status({ integrity: 'untouched', percent: 100 })
    const input = { mode: 'exclusive' as const, modeApplied: true, expectedEndpointId: XI1, waitedOut: false }
    expect(volumeStepState({ ...input, status: fine })).toBe('fine')
    expect(volumeStepState({ ...input, status: status({ lock: 'locked' }) })).toBe('fine')
    expect(volumeStepState({ ...input, mode: 'shared', status: status() })).toBe('shared')
    expect(volumeStepState({ ...input, mode: 'asio', expectedEndpointId: null, status: status() })).toBe('asio_unpaired')
    expect(
      volumeStepState({ ...input, modeApplied: false, status: status({ endpoint_id: LAPTOP }) }),
    ).toBe('mode_skipped')
  })

  it('expects the endpoint paired with the ASIO driver, else the chosen or default endpoint', () => {
    const drivers: OutputDeviceDto[] = [
      { id: 'ONIX_XI1 ASIO', name: 'ONIX_XI1 ASIO', backend: 'asio', is_default: true, dll_path: null, dop_enabled: false, is_known_dop: true, endpoint_id: XI1 },
    ]
    expect(expectedVolumeEndpoint('asio', null, 'ONIX_XI1 ASIO', drivers, LAPTOP)).toBe(XI1)
    expect(expectedVolumeEndpoint('asio', null, 'Unknown', drivers, LAPTOP)).toBeNull()
    expect(expectedVolumeEndpoint('exclusive', null, null, drivers, LAPTOP)).toBe(LAPTOP)
    expect(expectedVolumeEndpoint('exclusive', XI1, null, drivers, LAPTOP)).toBe(XI1)
  })

  it('skipping step 3 dismisses the consent so the old dialog does not pop up', () => {
    const wiz = new SetupWizardStore(memoryStorage())
    wiz.start()
    const dismiss = vi.fn()
    wiz.skipVolume(dismiss)
    expect(dismiss).toHaveBeenCalledTimes(1)
    expect(wiz.step).toBe('done')
  })

  it('ignores clicks right after entering a step', () => {
    const wiz = new SetupWizardStore(memoryStorage())
    wiz.start()
    expect(wiz.clickGuardActive(wiz.enteredStepAt + 100)).toBe(true)
    expect(wiz.clickGuardActive(wiz.enteredStepAt + 800)).toBe(false)
  })
})

describe('Finishing', () => {
  it('writes the flag and closes', () => {
    const storage = memoryStorage()
    const wiz = new SetupWizardStore(storage)
    wiz.start()
    wiz.finish()
    expect(storage.data[SETUP_COMPLETED_KEY]).toBe('1')
    expect(wiz.open).toBe(false)
  })

  it('offers adding a folder only once the catalog has loaded and is empty', () => {
    expect(shouldOfferAddFolder(false, 0)).toBe(false)
    expect(shouldOfferAddFolder(true, 0)).toBe(true)
    expect(shouldOfferAddFolder(true, 2)).toBe(false)
  })
})
