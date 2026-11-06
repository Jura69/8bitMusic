import { afterEach, describe, expect, it, vi } from 'vitest'
import * as commands from '../api/commands'
import type { AppSettings, OutputDeviceDto } from '../api/types'
import { compatStore } from '../stores/compat.svelte'
import {
  OutputChoiceStore,
  asioCandidatesFor,
  currentChoiceFromSettings,
  isNoopChoice,
  pairNameLooksRelated,
  pickAsioDriver,
  recommendMode,
  shouldShowBypassSafety,
} from '../stores/output-choice.svelte'
import { playerStore } from '../stores/player.svelte'

const XI1 = '{xi1}'
const LAPTOP = '{laptop}'

function driver(id: string, endpoint: string | null, wrapper = false): OutputDeviceDto {
  return {
    id,
    name: id,
    backend: 'asio',
    is_default: false,
    dll_path: 'C:\\drv.dll',
    dop_enabled: false,
    is_known_dop: false,
    is_wrapper: wrapper,
    endpoint_id: endpoint,
  }
}

function settings(over: Partial<AppSettings> = {}): AppSettings {
  return {
    backend: 'wasapi_exclusive',
    device_id: null,
    dsd_mode: 'dop',
    dop_enabled_devices: [],
    shared_devices: [],
    ...over,
  }
}

afterEach(() => {
  vi.restoreAllMocks()
  compatStore.effectiveDeviceId = null
  compatStore.sharedDevices = []
})

describe('Mode recommendation', () => {
  it('recommends ASIO only for exactly one own driver of the endpoint', () => {
    const one = [driver('ONIX_XI1 ASIO', XI1), driver('ASIO4ALL v2', XI1, true)]
    expect(asioCandidatesFor(XI1, one).map((d) => d.id)).toEqual(['ONIX_XI1 ASIO'])
    expect(recommendMode(XI1, one)).toBe('asio')
    expect(recommendMode(LAPTOP, one)).toBe('exclusive')
    expect(recommendMode(XI1, [...one, driver('Other ASIO', XI1)])).toBe('exclusive')
    expect(recommendMode(XI1, [driver('ASIO4ALL v2', XI1, true)])).toBe('exclusive')
    expect(recommendMode(null, one)).toBe('exclusive')
  })

  it('reads the current choice and spots a no-op', () => {
    const asio = currentChoiceFromSettings(settings({ backend: 'asio', device_id: 'ONIX_XI1 ASIO' }), null)
    expect(asio).toEqual({ mode: 'asio', endpointId: null, asioDriver: 'ONIX_XI1 ASIO' })
    const shared = currentChoiceFromSettings(settings({ shared_devices: [XI1] }), XI1)
    expect(shared).toEqual({ mode: 'shared', endpointId: null, asioDriver: null })
    expect(isNoopChoice(shared, { mode: 'shared', endpointId: null, asioDriver: null })).toBe(true)
    expect(isNoopChoice(shared, { mode: 'shared', endpointId: XI1, asioDriver: null })).toBe(false)
    expect(isNoopChoice(asio, { mode: 'asio', endpointId: XI1, asioDriver: 'ONIX_XI1 ASIO' })).toBe(true)
    expect(isNoopChoice(asio, { mode: 'exclusive', endpointId: XI1, asioDriver: null })).toBe(false)
  })

  it('picks the driver paired with the chosen endpoint, not the current one', () => {
    const xi1 = driver('ONIX_XI1 ASIO', XI1)
    const other = driver('Other DAC ASIO', LAPTOP)
    expect(pickAsioDriver(null, [other], 'ONIX_XI1 ASIO', [xi1, other])).toBe('Other DAC ASIO')
    expect(pickAsioDriver(null, [xi1], 'ONIX_XI1 ASIO', [xi1])).toBe('ONIX_XI1 ASIO')
    expect(pickAsioDriver('Picked', [xi1], 'ONIX_XI1 ASIO', [xi1])).toBe('Picked')
    expect(pickAsioDriver(null, [], 'ONIX_XI1 ASIO', [xi1, other])).toBe('ONIX_XI1 ASIO')
    expect(pickAsioDriver(null, [], null, [other])).toBe('Other DAC ASIO')
  })

  it('always shows the Windows volume safety line for ASIO and Exclusive', () => {
    expect(shouldShowBypassSafety(null, 'exclusive')).toBe(true)
    expect(shouldShowBypassSafety(null, 'asio')).toBe(true)
    expect(shouldShowBypassSafety('asio', 'shared')).toBe(true)
    expect(shouldShowBypassSafety('shared', 'exclusive')).toBe(false)
    expect(shouldShowBypassSafety(null, 'shared')).toBe(false)
  })

  it('warns when an endpoint name does not mention the driver device', () => {
    expect(pairNameLooksRelated('ONIX_XI1 ASIO', 'Speakers (ONIX XI1)')).toBe(true)
    expect(pairNameLooksRelated('ONIX_XI1 ASIO', 'Speakers (Realtek(R) Audio)')).toBe(false)
  })
})

describe('applyMode', () => {
  function wire(sequence: AppSettings[]) {
    const calls: string[] = []
    const settingsSpy = vi.spyOn(commands, 'apiOutputSettings')
    sequence.forEach((s) => settingsSpy.mockResolvedValueOnce(s))
    settingsSpy.mockResolvedValue(sequence[sequence.length - 1])
    const select = vi.spyOn(playerStore, 'selectOutput').mockImplementation(async (b, id) => {
      calls.push(`select:${b}:${id}`)
      return true
    })
    const shared = vi.spyOn(compatStore, 'setSharedForDevice').mockImplementation(async (id, on) => {
      calls.push(`shared:${id}:${on}`)
      return true
    })
    vi.spyOn(compatStore, 'refreshCompatState').mockResolvedValue()
    return { calls, select, shared }
  }

  it('does nothing when the choice matches the current setup', async () => {
    const { select, shared } = wire([settings({ device_id: XI1 })])
    const result = await new OutputChoiceStore().applyMode(XI1, 'exclusive')
    expect(result.ok).toBe(true)
    expect(select).not.toHaveBeenCalled()
    expect(shared).not.toHaveBeenCalled()
  })

  it('selects the WASAPI endpoint before turning Shared on', async () => {
    const { calls } = wire([settings({ backend: 'asio', device_id: 'ONIX_XI1 ASIO' }), settings({ device_id: XI1, shared_devices: [XI1] })])
    const result = await new OutputChoiceStore().applyMode(XI1, 'shared')
    expect(result.ok).toBe(true)
    expect(calls).toEqual([`select:wasapi_exclusive:${XI1}`, `shared:${XI1}:true`])
  })

  it('applies Shared to the current Windows default while keeping device_id null', async () => {
    const { calls } = wire([settings({ device_id: XI1 }), settings({ shared_devices: [LAPTOP] })])
    compatStore.effectiveDeviceId = LAPTOP
    const result = await new OutputChoiceStore().applyMode(null, 'shared')
    expect(result.ok).toBe(true)
    expect(calls).toEqual(['select:wasapi_exclusive:null', `shared:${LAPTOP}:true`])
  })

  it('fails without touching Shared when the default endpoint is unknown', async () => {
    const { shared } = wire([settings({ device_id: XI1 })])
    const result = await new OutputChoiceStore().applyMode(null, 'shared')
    expect(result.ok).toBe(false)
    expect(shared).not.toHaveBeenCalled()
  })

  it('stops after a failed select and reports a failed Shared toggle', async () => {
    const first = wire([settings({ backend: 'asio', device_id: 'X' })])
    first.select.mockResolvedValueOnce(false)
    expect((await new OutputChoiceStore().applyMode(XI1, 'shared')).ok).toBe(false)
    expect(first.shared).not.toHaveBeenCalled()
    vi.restoreAllMocks()
    const second = wire([settings({ backend: 'asio', device_id: 'X' })])
    second.shared.mockResolvedValueOnce(false)
    expect((await new OutputChoiceStore().applyMode(XI1, 'shared')).ok).toBe(false)
  })

  it('selects the ASIO driver and verifies the result', async () => {
    const { calls } = wire([settings({ device_id: XI1 }), settings({ backend: 'asio', device_id: 'ONIX_XI1 ASIO' })])
    const result = await new OutputChoiceStore().applyMode(XI1, 'asio', 'ONIX_XI1 ASIO')
    expect(result.ok).toBe(true)
    expect(calls).toEqual(['select:asio:ONIX_XI1 ASIO'])
  })

  it('rejects a second call while one is running', async () => {
    wire([settings({ backend: 'asio', device_id: 'X' }), settings({ device_id: XI1 })])
    const store = new OutputChoiceStore()
    const firstCall = store.applyMode(XI1, 'exclusive')
    const second = await store.applyMode(XI1, 'exclusive')
    expect(second.ok).toBe(false)
    expect((await firstCall).ok).toBe(true)
  })
})
