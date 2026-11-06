import type { ReasonCode } from '../types'

export interface ReasonCopyEntry {
  short: string
  info: string
  safety?: boolean
}

export interface ResolvedReasonCopy {
  short: string
  info: string | null
  safety: boolean
}

const REPORT_BUG = 'Hãy báo lỗi trên trang GitHub của 8bitMusic'
const CLOSE_HEAVY_APPS = 'Đóng bớt app nặng rồi phát lại bài'

export const REASON_COPY_VI: Readonly<Record<ReasonCode, ReasonCopyEntry>> = {
  NO_ACTIVE_SESSION: { short: 'Chưa phát bài nào', info: '' },
  NON_EXCLUSIVE_BACKEND: {
    short: 'Đang ở chế độ chia sẻ (Shared)',
    info: 'Windows trộn âm thanh của mọi app và có thể đổi tần số mẫu. Muốn Bit-perfect, chọn ASIO hoặc Exclusive trong Cài đặt › Âm thanh.',
  },
  LOSSY_TRANSPORT: {
    short: 'Bluetooth nén lại âm thanh trước khi phát',
    info: 'Mọi chuẩn Bluetooth đều nén âm thanh. Cắm DAC qua USB để nghe Bit-perfect (SBC, AAC, LDAC, LC3).',
  },
  UNVERIFIED_ASIO_WRAPPER: {
    short: 'Driver ASIO trung gian, không đảm bảo Bit-perfect',
    info: 'Driver như ASIO4ALL hay FlexASIO đi qua Windows nên không chắc giữ nguyên từng bit. Dùng driver riêng của hãng DAC hoặc chế độ Exclusive.',
  },
  LOSSY_SOURCE: {
    short: 'File nén mất dữ liệu (như MP3, AAC)',
    info: 'File này đã mất một phần dữ liệu khi nén nên không còn bản gốc để giữ nguyên. App vẫn phát chính xác nhất có thể.',
  },
  FLOAT_SOURCE: {
    short: 'File dạng số thực (float), app phải đổi trước khi gửi',
    info: 'App luôn gửi số nguyên tới DAC nên phải đổi file float sang số nguyên. Âm thanh vẫn chuẩn nhưng không còn đúng từng bit của file.',
  },
  FORMAT_MISMATCH: {
    short: 'DAC đang chạy định dạng khác với file',
    info: 'DAC không nhận đúng độ sâu bit hoặc tần số của file nên tín hiệu phải đổi trước khi tới DAC. Thử chế độ phát khác trong Cài đặt › Âm thanh.',
  },
  UNDERRUN: {
    short: 'Âm thanh bị ngắt quãng',
    info: `Máy tính gửi dữ liệu không kịp nên âm thanh bị hụt một đoạn ngắn. ${CLOSE_HEAVY_APPS} (buffer underrun).`,
  },
  SILENCE_INSIDE_DATA: {
    short: 'Có khoảng lặng chen giữa bài',
    info: `Dữ liệu tới chậm nên app phải chèn khoảng lặng; bài này không còn nguyên vẹn. ${CLOSE_HEAVY_APPS}.`,
  },
  WRITE_FAILURES: {
    short: 'Gửi dữ liệu tới DAC bị lỗi',
    info: 'Driver từ chối một phần dữ liệu, thường do cáp USB lỏng hoặc driver lỗi. Thử cắm lại DAC.',
  },
  PADDING_VIOLATION: {
    short: 'Dữ liệu gửi tới DAC bị sai',
    info: `Đây là lỗi của app, không phải của DAC. ${REPORT_BUG} (padding violation).`,
  },
  DOP_MARKER_VIOLATION: {
    short: 'Khung DSD (DoP) bị sai, DAC có thể phát tiếng ồn',
    info: `Đây là lỗi của app. Hãy dừng phát và báo lỗi trên trang GitHub của 8bitMusic (DoP marker).`,
    safety: true,
  },
  ENDPOINT_VOLUME_ALTERED: {
    short: 'Volume Windows dưới 100% đã làm giảm tín hiệu',
    info: 'Volume Windows giảm tín hiệu sau app, kể cả ở ASIO/Exclusive. Hạ âm lượng DAC trước, rồi bấm Khóa 100%. Bài đang phát vẫn tính là không Bit-perfect tới hết bài.',
  },
  ENDPOINT_VOLUME_UNVERIFIED: {
    short: 'Chưa đọc được volume Windows của thiết bị',
    info: 'Vì vậy chưa chắc tín hiệu còn nguyên vẹn. Với driver ASIO, hãy ghép driver với thiết bị trong Cài đặt › Âm thanh.',
  },
  SOFTWARE_VOLUME_MODIFIED: {
    short: 'Volume phần mềm đang đổi tín hiệu',
    info: 'Âm lượng chỉnh bằng phần mềm làm thay đổi từng mẫu. Hãy chỉnh âm lượng trên DAC.',
  },
  DSP_ACTIVE: {
    short: 'Đang có xử lý âm thanh (DSP)',
    info: 'Bộ xử lý như EQ hay đổi tần số mẫu làm thay đổi tín hiệu (DSP, resampler).',
  },
}

export const COUNTED_REASON_CODES: ReadonlySet<ReasonCode> = new Set<ReasonCode>([
  'UNDERRUN',
  'SILENCE_INSIDE_DATA',
  'WRITE_FAILURES',
  'PADDING_VIOLATION',
  'DOP_MARKER_VIOLATION',
])

export function isReasonCode(code: string): code is ReasonCode {
  return Object.prototype.hasOwnProperty.call(REASON_COPY_VI, code)
}

export function reasonCopy(code: string, fallbackVi?: string | null): ResolvedReasonCopy {
  const fallback = (fallbackVi ?? '').trim()
  if (!isReasonCode(code)) {
    return { short: fallback || code, info: null, safety: false }
  }
  const entry = REASON_COPY_VI[code]
  const short = COUNTED_REASON_CODES.has(code) && fallback ? fallback : entry.short
  return { short, info: entry.info || null, safety: entry.safety === true }
}

export const BIT_PERFECT_COPY_VI = {
  badgeOk: 'Bit-perfect',
  badgeNotOk: 'Không Bit-perfect',
  badgeIdle: 'Chưa phát',
  dotOk: '●',
  dotWarn: '▲',
  info: 'DAC nhận đúng từng bit của file gốc, không bị Windows hay app nào thay đổi. Không Bit-perfect vẫn nghe bình thường; bấm huy hiệu để xem lý do.',
  triggerAria: 'Trạng thái Bit-perfect, bấm để xem lý do',
  popoverAria: 'Trạng thái Bit-perfect',
  headerOk: 'Bit-perfect',
  headerNotOk: 'Không Bit-perfect vì:',
  headerIdle: 'Chưa phát bài nào',
  lockButton: 'Khóa 100%…',
  softwareVolumeUntouched: 'Volume phần mềm: không dùng',
  softwareVolumeModified: 'Volume phần mềm: có dùng',
  dspBypassed: 'Xử lý âm thanh (DSP): tắt',
  dspActive: 'Xử lý âm thanh (DSP): bật',
} as const

export const SIGNAL_PATH_COPY_VI = {
  aria: 'Đường tín hiệu từ file tới DAC',
  title: 'Đường tín hiệu',
  titleInfo: 'Mắt xích màu vàng là chỗ làm mất Bit-perfect; bấm ⓘ ở đó để xem lý do.',
  statusIdle: 'Chưa phát',
  statusOk: '● Bit-perfect từ file tới DAC',
  statusWarn: '▲ Có chỗ làm mất Bit-perfect',
  nodeSource: 'File',
  nodeDecoder: 'Giải mã',
  nodeEngine: 'Xử lý',
  nodeBackend: 'Chế độ phát',
  nodeDevice: 'Thiết bị',
  noSource: 'Chưa có bài',
  noDevice: 'Chưa mở thiết bị',
  decoderQuantized: (codec: string) => `${codec} → đổi sang số nguyên`,
  decoderNative: (codec: string) => `${codec} nguyên bản`,
  decoderNativeGeneric: 'Nguyên bản',
  decoderWaiting: 'Chờ phát',
  engineNoDsp: 'Không xử lý',
  engineDsp: 'Có xử lý',
  engineNoSoftwareVolume: 'Không dùng volume phần mềm',
  engineSoftwareVolume: 'Có dùng volume phần mềm',
  backendAsio: 'ASIO',
  backendExclusive: 'Exclusive',
  backendShared: 'Shared',
  backendNone: 'Không có',
} as const
