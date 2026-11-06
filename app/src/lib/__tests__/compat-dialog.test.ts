import { describe, expect, it, vi } from 'vitest'
import * as commands from '../api/commands'
import { COMPAT_ACTION_LABELS_VI } from '../api/copy/incompat-copy-vi'
import type { AppSettings, IncompatPayload, PlayerSnapshotDto } from '../api/types'
import {
  actionLabelVi,
  buildIncompatDialogViewModel,
  CompatStore,
} from '../stores/compat.svelte'
import { PlayerStore } from '../stores/player.svelte'

const CANONICAL_RUST_INCOMPAT_JSON = JSON.stringify({
  kind: 'format_unsupported',
  message_vi:
    'Thiết bị đầu ra không hỗ trợ định dạng PCM 24-bit (3B) / 384 kHz / 2 kênh ở chế độ hiện tại.',
  details: [
    'Định dạng đã thử: PCM 24-bit (3B) / 384 kHz / 2 kênh',
    'HRESULT: 0x88890008 (AUDCLNT_E_UNSUPPORTED_FORMAT)',
  ],
  actions: ['use_shared', 'skip_track', 'choose_device'],
  device_id: 'ep-1',
  volume_warning_vi:
    'Exclusive bỏ qua âm lượng Windows — kiểm tra âm lượng trên DAC trước khi phát',
})

describe('IncompatPayload wire contract & IncompatibilityDialog view model', () => {
  it('parses canonical Rust JSON with details: string[] and volume_warning_vi: string', () => {
    const parsed = JSON.parse(CANONICAL_RUST_INCOMPAT_JSON) as IncompatPayload
    expect(Array.isArray(parsed.details)).toBe(true)
    expect(parsed.details).toEqual([
      'Định dạng đã thử: PCM 24-bit (3B) / 384 kHz / 2 kênh',
      'HRESULT: 0x88890008 (AUDCLNT_E_UNSUPPORTED_FORMAT)',
    ])
    expect(parsed.volume_warning_vi).toBe(
      'Exclusive bỏ qua âm lượng Windows — kiểm tra âm lượng trên DAC trước khi phát',
    )

    const vm = buildIncompatDialogViewModel(parsed)
    expect(vm.showDetails).toBe(true)
    expect(vm.detailLines).toHaveLength(2)
    expect(vm.showVolumeWarning).toBe(true)
    expect(vm.volumeWarningVi).toBe(parsed.volume_warning_vi)
    expect(vm.actionButtons.map((b) => b.action)).toEqual([
      'use_shared',
      'skip_track',
      'choose_device',
    ])
    expect(vm.actionButtons.map((b) => b.labelVi)).toEqual([
      actionLabelVi('use_shared'),
      actionLabelVi('skip_track'),
      actionLabelVi('choose_device'),
    ])
  })

  it('hides details when details array is empty and shows volume_warning_vi for reverse mode switch (use_exclusive)', () => {
    const dsdOnShared: IncompatPayload = {
      kind: 'dsd_requires_exclusive',
      message_vi: 'Nguồn DSD yêu cầu chế độ độc quyền (Exclusive).',
      details: [],
      actions: ['use_exclusive', 'skip_track', 'choose_device'],
      device_id: 'ep-1',
      volume_warning_vi: 'Cảnh báo âm lượng từ backend cho chuyển đổi chế độ',
    }
    const vm = buildIncompatDialogViewModel(dsdOnShared)
    expect(vm.showDetails).toBe(false)
    expect(vm.detailLines).toEqual([])
    expect(vm.showVolumeWarning).toBe(true)
    expect(vm.volumeWarningVi).toBe('Cảnh báo âm lượng từ backend cho chuyển đổi chế độ')
    expect(vm.actionButtons[0]).toEqual({
      action: 'use_exclusive',
      labelVi: COMPAT_ACTION_LABELS_VI.use_exclusive,
      isPrimary: true,
    })

    const asioFloatOnly: IncompatPayload = {
      kind: 'asio_float_only',
      message_vi: 'Driver ASIO chỉ hỗ trợ mẫu số thực (float).',
      details: ['ASIO driver only offers float sample types (19/20)'],
      actions: ['choose_device'],
      device_id: 'Fake ASIO Driver',
      volume_warning_vi: 'Cảnh báo âm lượng từ backend',
    }
    const asioVm = buildIncompatDialogViewModel(asioFloatOnly)
    expect(asioVm.showDetails).toBe(true)
    expect(asioVm.showVolumeWarning).toBe(false)
    expect(asioVm.actionButtons.map((b) => b.action)).toEqual(['choose_device'])
  })

  it('Escape / dismissIncompat clears dialog without invoking compat action or mutating settings', async () => {
    const spyApply = vi.spyOn(commands, 'apiOutputApplyCompatAction')
    const store = new CompatStore()
    const payload = JSON.parse(CANONICAL_RUST_INCOMPAT_JSON) as IncompatPayload
    store.activeIncompat = payload
    store.sharedDevices = []
    store.effectiveBackend = 'wasapi_exclusive'

    store.dismissIncompat()
    expect(store.activeIncompat).toBeNull()
    expect(store.sharedDevices).toEqual([])
    expect(store.effectiveBackend).toBe('wasapi_exclusive')
    expect(spyApply).not.toHaveBeenCalled()

    const mockSettings: AppSettings = {
      backend: 'wasapi_exclusive',
      device_id: null,
      dsd_mode: 'dop',
      dop_enabled_devices: [],
      shared_devices: ['ep-1'],
    }
    spyApply.mockResolvedValue(mockSettings)
    vi.spyOn(commands, 'apiPlayerSnapshot').mockResolvedValue(null)
    vi.spyOn(commands, 'apiOutputSettings').mockResolvedValue(mockSettings)
    vi.spyOn(commands, 'apiOutputDevices').mockResolvedValue([])

    await store.applyAction('use_shared', 'ep-1')
    expect(spyApply).toHaveBeenCalledWith('use_shared', 'ep-1')
    expect(store.sharedDevices).toEqual(['ep-1'])
    expect(store.effectiveBackend).toBe('wasapi_shared')
    vi.restoreAllMocks()
  })

  it('keeps PlayerStore.deviceId null when snapshot has device_id: null and effective_device_id set', () => {
    const pStore = new PlayerStore()
    const cStore = new CompatStore()
    const snap = {
      state: 'stopped',
      track_id: null,
      position_ms: 0,
      duration_ms: 0,
      underruns_track: 0,
      backend: 'wasapi_exclusive',
      effective_backend: 'wasapi_exclusive',
      effective_device_id: 'default-ep',
      device_id: null,
      dsd_mode: 'dop',
      dop_enabled: false,
      shared_devices: [],
      track: null,
      source_label: null,
      spec_warnings: [],
      device_label: null,
      bit_perfect: {
        ok: false,
        badge_label: 'Không bit-perfect',
        reasons_vi: ['Chưa có phiên phát đang hoạt động'],
        reason_codes: ['NO_ACTIVE_SESSION'],
        software_volume_untouched: true,
        dsp_bypassed: true,
      },
      volume_caps: {
        locked: true,
        reason_code: 'NO_HARDWARE_VOLUME',
        label_vi: 'Volume khóa',
        min_db: null,
        max_db: null,
        step_db: null,
      },
      volume_db: 0,
      last_error: null,
    } satisfies PlayerSnapshotDto

    pStore.applySnapshot(snap)
    cStore.syncFromSnapshot(snap)
    expect(pStore.deviceId).toBeNull()
    expect(cStore.effectiveDeviceId).toBe('default-ep')
  })
})
