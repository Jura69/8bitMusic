import type { CompatAction, IncompatKind } from '../types'

export interface IncompatCopyEntry {
  title: string
  short: string | null
  info: string | null
  shortFromMessage?: boolean
}

export const INCOMPAT_COPY_VI: Readonly<Record<IncompatKind, IncompatCopyEntry>> = {
  format_unsupported: {
    title: 'DAC không nhận định dạng bài này ở chế độ hiện tại',
    short: null,
    info: 'Mỗi DAC chỉ nhận một số tần số và độ sâu bit.',
  },
  exclusive_disabled: {
    title: 'Windows đang chặn chế độ dành riêng',
    short: 'Bật lại trong cài đặt âm thanh Windows, rồi bấm Thử lại.',
    info: 'Mở thuộc tính DAC, thẻ Nâng cao (Advanced), bật cả hai ô ở mục Chế độ độc quyền (Exclusive Mode).',
  },
  device_busy: {
    title: 'Thiết bị đang bị app khác dùng',
    short: 'Đóng app đó (trình phát khác, phần mềm thu âm) rồi bấm Thử lại.',
    info: 'Mỗi lúc chỉ một app được dùng riêng thiết bị.',
  },
  device_lost: {
    title: 'Mất kết nối với thiết bị',
    short: 'Kiểm tra cáp USB và nguồn DAC, rồi bấm Thử lại.',
    info: null,
  },
  driver_error: {
    title: 'Driver âm thanh báo lỗi',
    short: 'Bấm Thử lại; nếu vẫn lỗi, rút và cắm lại DAC.',
    info: 'Driver thường lỗi khi đang bận hoặc vừa đổi cài đặt.',
  },
  events_not_firing: {
    title: 'Driver không phản hồi',
    short: 'Bấm Thử lại, hoặc chọn chế độ hay thiết bị khác.',
    info: 'Driver nhận lệnh nhưng không phát; một số driver không hỗ trợ cách phát này.',
  },
  asio_float_only: {
    title: 'Driver ASIO này không dùng được với 8bitMusic',
    short: 'Hãy chọn chế độ Windows – dành riêng (Exclusive).',
    info: 'Driver này chỉ nhận số thực, còn app chỉ gửi số nguyên để giữ Bit-perfect (float).',
  },
  dsd_requires_exclusive: {
    title: 'Bài DSD chưa phát được',
    short: null,
    info: 'DSD đi qua chế độ chia sẻ, driver ASIO trung gian, hoặc tới DAC không hỗ trợ sẽ thành tiếng ồn. Chỉ bật DoP trong Cài đặt › Âm thanh › Nâng cao khi DAC hỗ trợ DSD.',
    shortFromMessage: true,
  },
}

export const COMPAT_ACTION_LABELS_VI: Readonly<Record<CompatAction, string>> = {
  use_shared: 'Dùng chế độ chia sẻ (không Bit-perfect)',
  use_exclusive: 'Về chế độ dành riêng (Exclusive)',
  retry: 'Thử lại',
  skip_track: 'Bỏ qua bài này',
  choose_device: 'Chọn thiết bị khác',
  open_sound_settings: 'Mở cài đặt âm thanh Windows',
}

export const INCOMPAT_DIALOG_COPY_VI = {
  fallbackTitle: 'Không phát được ở chế độ hiện tại',
  closeAria: 'Đóng, giữ nguyên cài đặt',
  close: 'Đóng',
  stopsPlayback: 'Đổi chế độ hoặc thiết bị sẽ dừng nhạc, không tự phát lại.',
} as const

export function incompatCopy(kind: string): IncompatCopyEntry | null {
  return Object.prototype.hasOwnProperty.call(INCOMPAT_COPY_VI, kind)
    ? INCOMPAT_COPY_VI[kind as IncompatKind]
    : null
}
