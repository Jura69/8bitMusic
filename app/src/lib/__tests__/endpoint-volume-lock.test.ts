import { describe, expect, it } from 'vitest'
import { buildSignalPathNodes } from '../api/signal-path-model'
import type { BitPerfectDto, EndpointVolumeStatusDto } from '../api/types'
import {
  endpointVolumeStore,
  formatRevertNotice,
  formatWindowsVolumeLabel,
} from '../stores/endpoint-volume.svelte'

function status(over: Partial<EndpointVolumeStatusDto>): EndpointVolumeStatusDto {
  return {
    endpoint_id: '{xi1}',
    name: 'Speakers (ONIX XI1)',
    percent: 100,
    muted: false,
    integrity: 'untouched',
    lock: 'locked',
    consent_required: false,
    ...over,
  }
}

describe('Windows endpoint volume labels', () => {
  it('describes locked, free, altered, muted and unverified states', () => {
    expect(formatWindowsVolumeLabel(status({}))).toBe('Volume Windows: đã khóa 100%')
    expect(formatWindowsVolumeLabel(status({ lock: 'unlocked' }))).toBe('Volume Windows: 100%')
    expect(formatWindowsVolumeLabel(status({ integrity: 'altered', percent: 48 }))).toBe(
      'Volume Windows: 48%, đang giảm tín hiệu',
    )
    expect(formatWindowsVolumeLabel(status({ integrity: 'altered', muted: true }))).toBe(
      'Volume Windows đang tắt tiếng',
    )
    expect(formatWindowsVolumeLabel(status({ integrity: 'unverified' }))).toBe(
      'Volume Windows: chưa đọc được',
    )
    expect(formatWindowsVolumeLabel(status({ integrity: 'not_applicable' }))).toBeNull()
  })

  it('tells the user to use the DAC after a revert', () => {
    const msg = formatRevertNotice({
      name: 'Speakers (ONIX XI1)',
      previous_percent: 30,
      previous_muted: false,
    })
    expect(msg).toContain('Speakers (ONIX XI1) được giữ ở 100%')
    expect(msg).toContain('vừa bị đổi thành 30%')
    expect(msg).toContain('âm lượng DAC')
    const balance = formatRevertNotice({ name: null, previous_percent: 100, previous_muted: false })
    expect(balance).toContain('vừa bị đổi thành lệch trái phải')
    const muted = formatRevertNotice({ name: null, previous_percent: 100, previous_muted: true })
    expect(muted).toContain('vừa bị đổi thành tắt tiếng')
  })
})

describe('Endpoint volume consent dialog state', () => {
  it('opens on consent_required, closes for the session after "Để sau", reopens on request', () => {
    endpointVolumeStore.status = status({
      integrity: 'altered',
      percent: 48,
      lock: 'unset',
      consent_required: true,
    })
    expect(endpointVolumeStore.consentOpen).toBe(true)
    endpointVolumeStore.dismissConsent()
    expect(endpointVolumeStore.consentOpen).toBe(false)
    endpointVolumeStore.requestLock()
    expect(endpointVolumeStore.consentOpen).toBe(true)
    endpointVolumeStore.dismissConsent()
    endpointVolumeStore.status = status({ lock: 'locked', consent_required: false })
    endpointVolumeStore.requestLock()
    expect(endpointVolumeStore.consentOpen).toBe(false)
    endpointVolumeStore.dismissConsent()
  })

  it('never opens without a resolved endpoint', () => {
    endpointVolumeStore.status = status({ endpoint_id: null, consent_required: true, lock: 'unset' })
    endpointVolumeStore.requestLock()
    expect(endpointVolumeStore.consentOpen).toBe(false)
    endpointVolumeStore.dismissConsent()
  })
})

describe('Signal path shows Windows volume on the device node', () => {
  it('routes endpoint reasons to the device node and appends the label', () => {
    const bp: BitPerfectDto = {
      ok: false,
      badge_label: 'Không bit-perfect',
      reasons_vi: ['Volume Windows đã giảm tín hiệu (không ở 100%) trong bài này'],
      reason_codes: ['ENDPOINT_VOLUME_ALTERED'],
      software_volume_untouched: true,
      dsp_bypassed: true,
    }
    const nodes = buildSignalPathNodes({
      sourceLabel: 'FLAC 24/96',
      backend: 'asio',
      deviceLabel: 'PCM 24/96',
      deviceName: 'ONIX_XI1 ASIO',
      bitPerfect: bp,
      windowsVolumeLabel: 'Volume Windows: 48%, đang giảm tín hiệu',
    })
    const device = nodes.find((n) => n.id === 'device')
    expect(device?.fault).toBe(true)
    expect(device?.reason_codes).toEqual(['ENDPOINT_VOLUME_ALTERED'])
    expect(device?.detail).toContain('Volume Windows: 48%')
    expect(reasonCodesOf(nodes, 'engine')).toEqual([])
  })
})

function reasonCodesOf(nodes: ReturnType<typeof buildSignalPathNodes>, id: string): string[] {
  return nodes.find((n) => n.id === id)?.reason_codes ?? []
}
