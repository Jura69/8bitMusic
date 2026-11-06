export type IconName =
  | 'info'
  | 'settings'
  | 'plug'
  | 'lock'
  | 'folder'
  | 'warning'
  | 'check'
  | 'close'
  | 'play'
  | 'pause'
  | 'prev'
  | 'next'
  | 'stop'
  | 'cover'
  | 'plus'
  | 'more'
  | 'refresh'
  | 'music'
  | 'album'
  | 'artist'
  | 'playlist'
  | 'now-playing'
  | 'chevron'

const CIRCLE_10 = 'M12 2a10 10 0 1 0 0 20a10 10 0 1 0 0-20Z'

export const ICON_PATHS: Readonly<Record<IconName, readonly string[]>> = {
  info: [CIRCLE_10, 'M12 16v-4', 'M12 8h.01'],
  settings: [
    'M12 9a3 3 0 1 0 0 6a3 3 0 1 0 0-6Z',
    'M12 5a7 7 0 1 0 0 14a7 7 0 1 0 0-14Z',
    'M12 2v3',
    'M12 19v3',
    'M2 12h3',
    'M19 12h3',
    'M4.9 4.9l2.1 2.1',
    'M17 17l2.1 2.1',
    'M4.9 19.1l2.1-2.1',
    'M17 7l2.1-2.1',
  ],
  plug: ['M9 2v6', 'M15 2v6', 'M6 8h12v3a6 6 0 0 1-12 0Z', 'M12 17v5'],
  lock: ['M5 11h14v10H5Z', 'M8 11V7a4 4 0 0 1 8 0v4'],
  folder: ['M3 6a1 1 0 0 1 1-1h5l2 2h9a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1Z'],
  warning: ['M12 3 2 20h20Z', 'M12 9v5', 'M12 17h.01'],
  check: ['M5 12l5 5L20 7'],
  close: ['M6 6l12 12', 'M18 6 6 18'],
  play: ['M7 4v16l13-8Z'],
  pause: ['M7 4h3v16H7Z', 'M14 4h3v16h-3Z'],
  prev: ['M18 5v14L8 12Z', 'M6 5v14'],
  next: ['M6 5v14l10-7Z', 'M18 5v14'],
  stop: ['M6 6h12v12H6Z'],
  cover: ['M3 3h18v18H3Z', 'M8 10a2 2 0 1 0 0-4a2 2 0 1 0 0 4Z', 'M21 15l-5-5L5 21'],
  plus: ['M12 5v14', 'M5 12h14'],
  more: ['M5 12h.01', 'M12 12h.01', 'M19 12h.01'],
  refresh: ['M20 11a8 8 0 1 0-2.3 5.7', 'M20 4v7h-7'],
  music: [
    'M9 18V5l12-2v13',
    'M6 21a3 3 0 1 0 0-6a3 3 0 1 0 0 6Z',
    'M18 19a3 3 0 1 0 0-6a3 3 0 1 0 0 6Z',
  ],
  album: [CIRCLE_10, 'M12 10a2 2 0 1 0 0 4a2 2 0 1 0 0-4Z'],
  artist: ['M12 12a4 4 0 1 0 0-8a4 4 0 1 0 0 8Z', 'M4 21a8 8 0 0 1 16 0'],
  playlist: ['M3 6h18', 'M3 12h18', 'M3 18h12'],
  'now-playing': ['M4 10v4', 'M8 6v12', 'M12 3v18', 'M16 8v8', 'M20 11v2'],
  chevron: ['M15 18l-6-6 6-6'],
}

export const FILLED_ICONS: ReadonlySet<IconName> = new Set<IconName>(['play', 'pause', 'prev', 'next', 'stop'])
