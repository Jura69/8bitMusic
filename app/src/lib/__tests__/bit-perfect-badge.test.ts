import { describe, expect, it } from 'vitest'
import { BIT_PERFECT_COPY_VI, REASON_COPY_VI } from '../api/copy/bit-perfect-copy-vi'
import type { BitPerfectDto } from '../api/types'
import {
  buildBitPerfectBadgeModel,
  formatDeviceBadge,
} from '../stores/compat.svelte'

function makeBitPerfect(
  ok: boolean,
  reason_codes: string[] = [],
  reasons_vi: string[] = [],
): BitPerfectDto {
  return {
    ok,
    badge_label: ok ? 'Bit-perfect' : 'Không bit-perfect',
    reasons_vi,
    reason_codes,
    software_volume_untouched: true,
    dsp_bypassed: true,
  }
}

describe('BitPerfectBadge idle & shared-mode display logic (R10 & R11)', () => {
  it('R11: renders neutral idle state ("— Chưa phát") when NO_ACTIVE_SESSION is present regardless of backend', () => {
    const idleDto = makeBitPerfect(
      false,
      ['NO_ACTIVE_SESSION'],
      ['Chưa có phiên phát đang hoạt động'],
    )
    for (const backend of ['wasapi_exclusive', 'wasapi_shared', 'asio'] as const) {
      const m = buildBitPerfectBadgeModel(idleDto, backend)
      expect(m.isIdle).toBe(true)
      expect(m.isSharedSession).toBe(false)
      expect(m.variant).toBe('idle')
      expect(m.badgeText).toBe(BIT_PERFECT_COPY_VI.badgeIdle)
      expect(m.headerText).toBe(BIT_PERFECT_COPY_VI.headerIdle)
      expect(m.reasons).toEqual([])
    }
  })

  it('R10: renders explicit shared warning ("WASAPI Shared — Không bit-perfect") when active on wasapi_shared', () => {
    const sharedDto = makeBitPerfect(
      false,
      ['NON_EXCLUSIVE_BACKEND'],
      ['Backend đầu ra không ở chế độ độc quyền (Exclusive)'],
    )
    const m = buildBitPerfectBadgeModel(sharedDto, 'wasapi_shared')
    expect(m.isIdle).toBe(false)
    expect(m.isSharedSession).toBe(true)
    expect(m.variant).toBe('warn')
    expect(m.badgeText).toBe('Không Bit-perfect')
    expect(m.headerText).toBe('Không Bit-perfect vì:')
    expect(m.reasons.map((r) => r.short)).toEqual([REASON_COPY_VI.NON_EXCLUSIVE_BACKEND.short])
    expect(m.reasons[0].info).toBe(REASON_COPY_VI.NON_EXCLUSIVE_BACKEND.info)
    expect(formatDeviceBadge('Speakers (ONIX XI1)', 'wasapi_exclusive', 'wasapi_shared')).toMatchObject({
      deviceText: 'ONIX XI1',
      modeText: 'Shared',
      isShared: true,
    })
  })

  it('renders green Bit-perfect badge for active lossless Exclusive/ASIO session and standard warning for lossy source', () => {
    const okDto = makeBitPerfect(true)
    const okModel = buildBitPerfectBadgeModel(okDto, 'wasapi_exclusive')
    expect(okModel.isIdle).toBe(false)
    expect(okModel.variant).toBe('ok')
    expect(okModel.badgeText).toBe('Bit-perfect')

    const lossyDto = makeBitPerfect(false, ['LOSSY_SOURCE'], ['Nguồn lossy'])
    const lossyModel = buildBitPerfectBadgeModel(lossyDto, 'wasapi_exclusive')
    expect(lossyModel.isIdle).toBe(false)
    expect(lossyModel.isSharedSession).toBe(false)
    expect(lossyModel.variant).toBe('warn')
    expect(lossyModel.badgeText).toBe('Không Bit-perfect')
    expect(lossyModel.reasons.map((r) => r.short)).toEqual([REASON_COPY_VI.LOSSY_SOURCE.short])

    const underrun = makeBitPerfect(false, ['UNDERRUN'], ['Âm thanh bị ngắt quãng 4 lần'])
    expect(buildBitPerfectBadgeModel(underrun, 'asio').reasons[0].short).toBe('Âm thanh bị ngắt quãng 4 lần')
  })
})
