export const SHELL_COPY_VI = {
  appName: '8bitMusic',
  searchPlaceholder: 'Tìm bài, album, nghệ sĩ…',
  searchAria: 'Tìm trong thư viện (Ctrl+F)',
  searchClearAria: 'Xóa tìm kiếm',
  settingsAria: 'Cài đặt',
  deviceBadgeAria: (device: string, mode: string) =>
    `Thiết bị phát: ${device}, chế độ ${mode}. Mở cài đặt âm thanh`,
  noDevice: 'Chưa chọn thiết bị',
} as const

export const PLAYER_COPY_VI = {
  barAria: 'Thanh phát nhạc',
  noTrack: 'Chưa chọn bài',
  noTrackHint: 'Chọn một bài trong thư viện để phát',
  openNowPlaying: 'Đang phát',
  nowPlayingAria: 'Đang phát',
  prev: 'Bài trước',
  play: 'Phát',
  pause: 'Tạm dừng',
  next: 'Bài tiếp',
  stop: 'Dừng',
  seekAria: 'Vị trí trong bài',
  coverModeAria: 'Xem ảnh bìa toàn cửa sổ (phím C)',
  coverModeViewAria: 'Ảnh bìa toàn cửa sổ',
  consoleModeAria: 'Xem chi tiết tín hiệu (phím C)',
  dacVolumeAria: 'Âm lượng DAC (dB)',
  volumeOnDac: 'Chỉnh âm lượng trên DAC',
  volumeOnDacInfo:
    'App cố ý không có thanh âm lượng vì chỉnh bằng phần mềm sẽ đổi tín hiệu. Hãy dùng núm hoặc nút trên DAC (hoặc trên amply).',
  nowPlayingEyebrow: 'Đang phát',
  coverAlt: (name: string) => `Ảnh bìa ${name}`,
  coverAltIdle: 'Ảnh bìa bài đang phát',
  reconnected: (device: string) => `Đã cắm lại ${device}`,
  closeAria: 'Đóng',
} as const
