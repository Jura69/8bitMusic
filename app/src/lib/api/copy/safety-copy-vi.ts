export const SAFETY_COPY_VI = {
  lowerDacBeforeLock:
    'Khóa 100% làm âm thanh to hơn đáng kể. Hãy hạ volume trên DAC xuống thấp trước, rồi chỉnh lại bằng núm hoặc nút trên DAC.',
  laptopSpeakersDoNotLock:
    'Loa laptop, hoặc thiết bị không có núm hay nút chỉnh âm lượng riêng: chọn “Không khóa thiết bị này”, vì khóa rồi sẽ không còn cách hạ âm lượng.',
  exclusiveMayBypassWindowsVolume:
    'Ở ASIO và Exclusive, volume Windows có thể không hạ được âm lượng nữa — kiểm tra âm lượng DAC trước khi phát.',
  thisModeMayBypassWindowsVolume:
    'Ở chế độ này, volume Windows có thể không hạ được âm lượng nữa — kiểm tra âm lượng DAC trước khi phát.',
  dopOnlyForDsdCapableDac:
    'Chỉ bật khi DAC hỗ trợ DSD; nếu không, loa hoặc tai nghe sẽ phát ra tiếng ồn tần số cao (tiếng rít chói, có thể rất to).',
} as const

export type SafetyCopyKey = keyof typeof SAFETY_COPY_VI
