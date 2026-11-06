import { describe, expect, it } from 'vitest'
import { BIT_PERFECT_COPY_VI, COUNTED_REASON_CODES, REASON_COPY_VI, reasonCopy } from '../api/copy/bit-perfect-copy-vi'
import { COMMON_COPY_VI } from '../api/copy/common-copy-vi'
import { ENDPOINT_VOLUME_COPY_VI } from '../api/copy/endpoint-volume-copy-vi'
import { COMPAT_ACTION_LABELS_VI, INCOMPAT_COPY_VI, INCOMPAT_DIALOG_COPY_VI, incompatCopy } from '../api/copy/incompat-copy-vi'
import { LIBRARY_COPY_VI } from '../api/copy/library-copy-vi'
import { OUTPUT_MODE_COPY_VI, OUTPUT_MODE_UI_COPY_VI } from '../api/copy/output-mode-copy-vi'
import { PLAYER_COPY_VI, SHELL_COPY_VI } from '../api/copy/player-copy-vi'
import reasonCodesFixture from '../api/copy/reason-codes.json'
import { SAFETY_COPY_VI } from '../api/copy/safety-copy-vi'
import { DOP_CONFIRM_COPY_VI, LIBRARY_SETTINGS_COPY_VI, SETTINGS_COPY_VI } from '../api/copy/settings-copy-vi'
import { SETUP_COPY_VI } from '../api/copy/setup-copy-vi'
import type { CompatAction, IncompatKind, ReasonCode } from '../api/types'

const ALL_REASON_CODES: readonly ReasonCode[] = [
  'NO_ACTIVE_SESSION',
  'NON_EXCLUSIVE_BACKEND',
  'LOSSY_TRANSPORT',
  'UNVERIFIED_ASIO_WRAPPER',
  'LOSSY_SOURCE',
  'FLOAT_SOURCE',
  'FORMAT_MISMATCH',
  'UNDERRUN',
  'SILENCE_INSIDE_DATA',
  'WRITE_FAILURES',
  'PADDING_VIOLATION',
  'DOP_MARKER_VIOLATION',
  'ENDPOINT_VOLUME_ALTERED',
  'ENDPOINT_VOLUME_UNVERIFIED',
  'SOFTWARE_VOLUME_MODIFIED',
  'DSP_ACTIVE',
]

const ALL_INCOMPAT_KINDS: readonly IncompatKind[] = [
  'format_unsupported',
  'exclusive_disabled',
  'device_busy',
  'device_lost',
  'driver_error',
  'events_not_firing',
  'asio_float_only',
  'dsd_requires_exclusive',
]

const ALL_ACTIONS: readonly CompatAction[] = [
  'use_shared',
  'use_exclusive',
  'retry',
  'skip_track',
  'choose_device',
  'open_sound_settings',
]

const CATALOGS: Record<string, object> = {
  BIT_PERFECT_COPY_VI,
  COMMON_COPY_VI,
  ENDPOINT_VOLUME_COPY_VI,
  COMPAT_ACTION_LABELS_VI,
  INCOMPAT_COPY_VI,
  INCOMPAT_DIALOG_COPY_VI,
  LIBRARY_COPY_VI,
  OUTPUT_MODE_COPY_VI,
  OUTPUT_MODE_UI_COPY_VI,
  PLAYER_COPY_VI,
  SHELL_COPY_VI,
  REASON_COPY_VI,
  SAFETY_COPY_VI,
  DOP_CONFIRM_COPY_VI,
  LIBRARY_SETTINGS_COPY_VI,
  SETTINGS_COPY_VI,
  SETUP_COPY_VI,
}

const FORBIDDEN_TERMS = [
  'InprocServer32',
  'phía Rust',
  'STREAM-MEASURED',
  'STUDIO CONSOLE',
  'bit-perfect',
  'ASIO dùng chung',
  'bỏ qua volume Windows',
  'bỏ qua âm lượng Windows',
]

function sampleArgs(fn: (...args: never[]) => string): string {
  const args = Array.from({ length: fn.length }, (_, i) => (i % 2 === 0 ? 'X' : 7)) as never[]
  return fn(...args)
}

function collectStrings(value: unknown, out: string[] = []): string[] {
  if (typeof value === 'string') out.push(value)
  else if (typeof value === 'function') out.push(sampleArgs(value as (...args: never[]) => string))
  else if (value && typeof value === 'object') Object.values(value).forEach((v) => collectStrings(v, out))
  return out
}

function isOneSentence(text: string): boolean {
  return !/[.!?…]\s+\S/.test(text.trim())
}

describe('Reason code catalog', () => {
  it('covers every engine code listed in the Rust fixture', () => {
    for (const code of reasonCodesFixture as string[]) {
      expect(ALL_REASON_CODES).toContain(code)
      expect(REASON_COPY_VI[code as ReasonCode]?.short).toBeTruthy()
    }
  })

  it('has an entry for every ReasonCode with a one-sentence short line', () => {
    for (const code of ALL_REASON_CODES) {
      const entry = REASON_COPY_VI[code]
      expect(entry.short.length).toBeGreaterThan(0)
      expect(isOneSentence(entry.short)).toBe(true)
      expect(entry.info.split(/(?<=\.)\s+/).filter(Boolean).length).toBeLessThanOrEqual(3)
    }
  })

  it('prefers the Rust text for counted reasons so the count stays visible', () => {
    expect(COUNTED_REASON_CODES.has('UNDERRUN')).toBe(true)
    expect(reasonCopy('UNDERRUN', 'Âm thanh bị ngắt quãng 3 lần').short).toBe('Âm thanh bị ngắt quãng 3 lần')
    expect(reasonCopy('UNDERRUN').short).toBe(REASON_COPY_VI.UNDERRUN.short)
  })

  it('uses the catalog line for uncounted reasons and keeps the info', () => {
    const copy = reasonCopy('LOSSY_SOURCE', 'Nguồn lossy')
    expect(copy.short).toBe(REASON_COPY_VI.LOSSY_SOURCE.short)
    expect(copy.info).toBe(REASON_COPY_VI.LOSSY_SOURCE.info)
  })

  it('falls back to reasons_vi, then the raw code, for unknown codes without throwing', () => {
    expect(reasonCopy('FUTURE_CODE', 'Lý do mới')).toEqual({ short: 'Lý do mới', info: null, safety: false })
    expect(reasonCopy('FUTURE_CODE').short).toBe('FUTURE_CODE')
    expect(reasonCopy('NO_ACTIVE_SESSION').info).toBeNull()
  })

  it('marks the DoP noise reason as a safety line', () => {
    expect(reasonCopy('DOP_MARKER_VIOLATION').safety).toBe(true)
  })
})

describe('Incompatibility catalog', () => {
  it('has a title for every kind and a label for every action', () => {
    for (const kind of ALL_INCOMPAT_KINDS) {
      expect(INCOMPAT_COPY_VI[kind].title.length).toBeGreaterThan(0)
      expect(incompatCopy(kind)).toBe(INCOMPAT_COPY_VI[kind])
    }
    for (const action of ALL_ACTIONS) expect(COMPAT_ACTION_LABELS_VI[action].length).toBeGreaterThan(0)
    expect(incompatCopy('unknown_kind')).toBeNull()
  })

  it('takes the DSD line from message_vi because one kind covers two errors', () => {
    expect(INCOMPAT_COPY_VI.dsd_requires_exclusive.shortFromMessage).toBe(true)
  })
})

describe('Safety lines', () => {
  it('every safety key is present and non-empty', () => {
    const keys = [
      'lowerDacBeforeLock',
      'laptopSpeakersDoNotLock',
      'exclusiveMayBypassWindowsVolume',
      'thisModeMayBypassWindowsVolume',
      'dopOnlyForDsdCapableDac',
    ] as const
    for (const key of keys) expect(SAFETY_COPY_VI[key].trim().length).toBeGreaterThan(20)
    expect(SAFETY_COPY_VI.lowerDacBeforeLock).toMatch(/hạ volume trên DAC/)
    expect(SAFETY_COPY_VI.dopOnlyForDsdCapableDac).toMatch(/tiếng ồn tần số cao/)
    expect(SAFETY_COPY_VI.laptopSpeakersDoNotLock).toMatch(/Không khóa thiết bị này/)
    expect(SAFETY_COPY_VI.exclusiveMayBypassWindowsVolume).toMatch(/kiểm tra âm lượng DAC trước khi phát/)
  })
})

describe('Whole catalog', () => {
  const all = Object.entries(CATALOGS).flatMap(([name, catalog]) =>
    collectStrings(catalog).map((text) => ({ name, text })),
  )

  it('contains no internal jargon, lowercase bit-perfect or misleading volume claim', () => {
    for (const { name, text } of all) {
      for (const term of FORBIDDEN_TERMS) {
        expect(`${name}: ${text}`.includes(term), `${name} chứa "${term}": ${text}`).toBe(false)
      }
    }
  })

  it('contains no emoji', () => {
    for (const { name, text } of all) {
      expect(/\p{Extended_Pictographic}/u.test(text), `${name}: ${text}`).toBe(false)
    }
  })

  it('uses the three agreed mode names', () => {
    expect(OUTPUT_MODE_COPY_VI.asio.label).toBe('Driver riêng của DAC (ASIO)')
    expect(OUTPUT_MODE_COPY_VI.exclusive.label).toBe('Windows – dành riêng (Exclusive)')
    expect(OUTPUT_MODE_COPY_VI.shared.label).toBe('Windows – chia sẻ (Shared)')
  })
})
