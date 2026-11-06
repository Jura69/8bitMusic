import type { OutputMode } from '../types'

export interface OutputModeCopyEntry {
  label: string
  badge: string
  tagline: string
  info: string
}

export const OUTPUT_MODE_COPY_VI: Readonly<Record<OutputMode, OutputModeCopyEntry>> = {
  asio: {
    label: 'Driver riêng của DAC (ASIO)',
    badge: 'ASIO',
    tagline: 'Bit-perfect; phát DSD gốc nếu DAC hỗ trợ.',
    info: 'Âm thanh đi qua driver của hãng DAC, không qua bộ trộn của Windows. Thường là lựa chọn tốt nhất nếu DAC có driver riêng.',
  },
  exclusive: {
    label: 'Windows – dành riêng (Exclusive)',
    badge: 'Exclusive',
    tagline: 'Bit-perfect; app khác tạm im khi đang phát.',
    info: 'Windows nhường riêng thiết bị cho 8bitMusic nên âm thanh không bị trộn hay đổi.',
  },
  shared: {
    label: 'Windows – chia sẻ (Shared)',
    badge: 'Shared',
    tagline: 'Nghe chung với app khác; không Bit-perfect.',
    info: 'Windows trộn âm thanh của mọi app và có thể đổi tần số mẫu. Dùng khi DAC không chạy được hai chế độ kia.',
  },
}

export const OUTPUT_MODE_UI_COPY_VI = {
  sectionTitle: 'Chế độ phát',
  sectionInfo: 'Cách app gửi âm thanh tới DAC. Chưa chắc thì chọn mục “Khuyên dùng”.',
  recommended: 'Khuyên dùng',
  asioNoDriver: 'Máy chưa có driver ASIO nào',
  asioNoDriverInfo: 'Nếu hãng DAC có driver riêng, tải từ trang của hãng rồi cài.',
  driverLabel: 'Driver',
  wrapperSuffix: '(trung gian)',
  appliesTo: (deviceName: string) => `Áp dụng cho ${deviceName}`,
  windowsDefaultDevice: 'thiết bị mặc định hiện tại của Windows',
  applying: 'Đang áp dụng…',
  applyFailed: 'Chưa đổi được chế độ phát.',
} as const
