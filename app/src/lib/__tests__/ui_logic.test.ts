import { describe, expect, it, vi } from 'vitest'
import {
  formatDsdTier,
  formatDurationMs,
  formatMeasuredTrackSpec,
  formatRateKhz,
  formatSignalChain,
  type PlayerSnapshotDto,
} from '../api/types'
import { LibraryStore, SEARCH_DEBOUNCE_MS, TRACK_PAGE_SIZE } from '../stores/library.svelte'
import { PlayerStore } from '../stores/player.svelte'

describe('MeasuredSpec & Signal Chain formatting', () => {
  it('formats standard and zero-padded PCM tracks truthfully', () => {
    expect(
      formatMeasuredTrackSpec({
        codec: 'FLAC',
        sample_rate: 96_000,
        bit_depth: 20,
        effective_bits: 16,
        dsd_rate: null,
        lossless: true,
      }),
    ).toBe('FLAC 20/96 (thực tế 16-bit)')

    expect(
      formatMeasuredTrackSpec({
        codec: 'FLAC',
        sample_rate: 96_000,
        bit_depth: 24,
        effective_bits: 24,
        dsd_rate: null,
        lossless: true,
      }),
    ).toBe('FLAC 24/96')
  })

  it('formats DSD and Lossy tracks accurately', () => {
    expect(
      formatMeasuredTrackSpec({
        codec: 'DSF',
        sample_rate: 5_644_800,
        bit_depth: 1,
        effective_bits: null,
        dsd_rate: 5_644_800,
        lossless: true,
      }),
    ).toBe('DSF DSD128')

    expect(
      formatMeasuredTrackSpec({
        codec: 'MP3',
        sample_rate: 44_100,
        bit_depth: null,
        effective_bits: null,
        dsd_rate: null,
        lossless: false,
      }),
    ).toBe('MP3 44.1 kHz (Lossy)')
  })

  it('formats signal chain and durations', () => {
    expect(
      formatSignalChain('FLAC 24/96', '24-bit packed 96 kHz, WASAPI Exclusive'),
    ).toBe('FLAC 24/96 → 24-bit packed 96 kHz, WASAPI Exclusive')
    expect(formatDurationMs(165_400)).toBe('02:45')
    expect(formatRateKhz(176_400)).toBe('176.4')
    expect(formatDsdTier(2_822_400)).toBe('DSD64')
  })
})

describe('PlayerStore runes & visibility throttling', () => {
  it('applies snapshots, Vietnamese bit-perfect reasons, and throttles hidden ticks to 4 Hz', () => {
    const store = new PlayerStore()
    const snap: PlayerSnapshotDto = {
      state: 'playing',
      track_id: 7,
      position_ms: 1200,
      duration_ms: 180_000,
      underruns_track: 0,
      backend: 'asio',
      device_id: 'ONIX_XI1 ASIO',
      dsd_mode: 'native',
      dop_enabled: true,
      track: null,
      source_label: 'DSF DSD128',
      spec_warnings: ['Header khai báo 20-bit, dữ liệu dùng 24-bit'],
      device_label: 'DSD128 Native, ASIO',
      bit_perfect: {
        ok: true,
        badge_label: 'Bit-perfect',
        reasons_vi: [],
        reason_codes: [],
        software_volume_untouched: true,
        dsp_bypassed: true,
      },
      volume_caps: {
        locked: true,
        reason_code: 'ASIO_NO_VOLUME',
        label_vi: 'Volume: khóa 100% — chỉnh trên DAC/amp',
        min_db: null,
        max_db: null,
        step_db: null,
      },
      volume_db: 0,
      last_error: null,
    }

    store.applySnapshot(snap)
    expect(store.bitPerfect.ok).toBe(true)
    expect(store.bitPerfect.badge_label).toBe('Bit-perfect')
    expect(store.deviceLabel).toBe('DSD128 Native, ASIO')
    expect(store.specWarnings).toEqual(['Header khai báo 20-bit, dữ liệu dùng 24-bit'])

    // Throttle when window is hidden (< 250ms skipped)
    store.isHidden = true
    store.applyTick(
      {
        position_ms: 2000,
        duration_ms: 180_000,
        state: 'playing',
        underruns_track: 0,
        bit_perfect_ok: true,
      },
      1000,
    )
    expect(store.positionMs).toBe(2000)

    store.applyTick(
      {
        position_ms: 2100,
        duration_ms: 180_000,
        state: 'playing',
        underruns_track: 0,
        bit_perfect_ok: true,
      },
      1100,
    )
    expect(store.positionMs).toBe(2000)

    store.applyTick(
      {
        position_ms: 2300,
        duration_ms: 180_000,
        state: 'playing',
        underruns_track: 1,
        bit_perfect_ok: false,
      },
      1300,
    )
    expect(store.positionMs).toBe(2300)
    expect(store.bitPerfect.ok).toBe(false)
    expect(store.bitPerfect.badge_label).toBe('Không bit-perfect')
  })
})

describe('LibraryStore search debounce & virtualizer paging guards', () => {
  it('debounces search queries by 150ms and skips mid-scan paging', () => {
    vi.useFakeTimers()
    const lib = new LibraryStore()
    const spy = vi.spyOn(lib, 'runSearchNow').mockResolvedValue()

    lib.setSearchQuery('T')
    lib.setSearchQuery('Tr')
    lib.setSearchQuery('Trịnh')
    expect(spy).not.toHaveBeenCalled()

    vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS - 10)
    expect(spy).not.toHaveBeenCalled()

    vi.advanceTimersByTime(20)
    expect(spy).toHaveBeenCalledTimes(1)
    expect(spy).toHaveBeenCalledWith('Trịnh')

    // Mid-scan guard prevents virtualizer page fetches while scanning
    const pageSpy = vi.spyOn(lib, 'loadPage').mockResolvedValue()
    lib.totalTracks = 10_000
    lib.isScanning = true
    lib.ensureRangeLoaded(0, TRACK_PAGE_SIZE * 2)
    expect(pageSpy).not.toHaveBeenCalled()

    lib.isScanning = false
    lib.ensureRangeLoaded(0, TRACK_PAGE_SIZE + 5)
    expect(pageSpy).toHaveBeenCalledWith(0)
    expect(pageSpy).toHaveBeenCalledWith(1)

    vi.useRealTimers()
  })
})
