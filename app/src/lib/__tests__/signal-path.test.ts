import { describe, expect, it, vi } from 'vitest'
import * as commands from '../api/commands'
import { REASON_COPY_VI } from '../api/copy/bit-perfect-copy-vi'
import {
  buildSignalPathNodes, reasonCodeToNodeId,
  type AlbumDto, type BitPerfectDto, type TrackDto,
} from '../api/types'
import {
  CATALOG_PAGE_SIZE, fetchAllAlbumTracks, fetchAllCatalogPages, LibraryStore,
} from '../stores/library.svelte'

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

describe('SignalPathDiagram pure mapping (Scenarios #1 and #2)', () => {
  it('Scenario #1: FLAC 24/96 + WASAPI Exclusive OK produces 5 green (ok) nodes', () => {
    const nodes = buildSignalPathNodes({
      sourceLabel: 'FLAC 24/96', codec: 'FLAC', backend: 'wasapi_exclusive',
      deviceLabel: '24-bit packed 96 kHz, WASAPI Exclusive', deviceName: 'SHANLING ONIX Alpha XI1',
      bitPerfect: makeBitPerfect(true),
    })
    expect(nodes.map((n) => n.id)).toEqual(['source', 'decoder', 'engine', 'backend', 'device'])
    for (const node of nodes) {
      expect(node.status).toBe('ok')
      expect(node.fault).toBe(false)
      expect(node.reasons_vi).toEqual([])
    }
    expect(nodes[0].detail).toBe('FLAC 24/96')
    expect(nodes[1].detail).toBe('FLAC nguyên bản')
    expect(nodes[2].detail).toBe('Không xử lý • Không dùng volume phần mềm')
    expect(nodes[3].detail).toBe('Exclusive')
    expect(nodes[4].detail).toContain('24-bit packed 96 kHz, WASAPI Exclusive')
  })

  it('Scenario #2a: MP3 (LOSSY_SOURCE) marks only the source node yellow with Vietnamese reason', () => {
    const nodes = buildSignalPathNodes({
      sourceLabel: 'MP3 44.1 kHz (Lossy)', codec: 'MP3', backend: 'wasapi_exclusive',
      deviceLabel: '32-bit 44.1 kHz, WASAPI Exclusive',
      bitPerfect: makeBitPerfect(false, ['LOSSY_SOURCE'], ['Nguồn lossy']),
    })
    const byId = Object.fromEntries(nodes.map((n) => [n.id, n]))
    expect(byId.source.status).toBe('warn')
    expect(byId.source.fault).toBe(true)
    expect(byId.source.reasons_vi).toEqual([REASON_COPY_VI.LOSSY_SOURCE.short])
    expect(byId.source.reasons[0].info).toBe(REASON_COPY_VI.LOSSY_SOURCE.info)
    expect([byId.decoder.status, byId.engine.status, byId.backend.status, byId.device.status]).toEqual([
      'ok', 'ok', 'ok', 'ok',
    ])
  })

  it('Scenario #2b: WAV float (FLOAT_SOURCE) marks only the source node yellow with Vietnamese reason', () => {
    const nodes = buildSignalPathNodes({
      sourceLabel: 'WAV 32-bit float/48', codec: 'WAV', backend: 'wasapi_exclusive',
      deviceLabel: '32-bit 48 kHz, WASAPI Exclusive',
      bitPerfect: makeBitPerfect(false, ['FLOAT_SOURCE'], ['Nguồn PCM số thực (float)']),
    })
    const byId = Object.fromEntries(nodes.map((n) => [n.id, n]))
    expect(byId.source.status).toBe('warn')
    expect(byId.source.fault).toBe(true)
    expect(byId.source.reasons_vi).toEqual([REASON_COPY_VI.FLOAT_SOURCE.short])
    expect([byId.decoder.status, byId.engine.status, byId.backend.status, byId.device.status]).toEqual([
      'ok', 'ok', 'ok', 'ok',
    ])
  })

  it('Scenario #2c: Underrun (UNDERRUN) marks only the engine node yellow with Vietnamese reason', () => {
    const nodes = buildSignalPathNodes({
      sourceLabel: 'FLAC 24/96', codec: 'FLAC', backend: 'wasapi_exclusive',
      deviceLabel: '24-bit packed 96 kHz, WASAPI Exclusive',
      bitPerfect: makeBitPerfect(false, ['UNDERRUN'], ['Xảy ra hụt bộ đệm (underrun): 3 lần']),
    })
    const byId = Object.fromEntries(nodes.map((n) => [n.id, n]))
    expect(byId.engine.status).toBe('warn')
    expect(byId.engine.fault).toBe(true)
    expect(byId.engine.reasons_vi).toEqual(['Xảy ra hụt bộ đệm (underrun): 3 lần'])
    expect([byId.source.status, byId.decoder.status, byId.backend.status, byId.device.status]).toEqual([
      'ok', 'ok', 'ok', 'ok',
    ])
  })

  it('Scenario #2d: Shared / Non-exclusive backend (NON_EXCLUSIVE_BACKEND) marks only backend yellow', () => {
    const nodes = buildSignalPathNodes({
      sourceLabel: 'FLAC 16/44.1', codec: 'FLAC', backend: 'wasapi_shared',
      deviceLabel: '16-bit 44.1 kHz, Shared',
      bitPerfect: makeBitPerfect(
        false, ['NON_EXCLUSIVE_BACKEND'], ['Backend đầu ra không ở chế độ độc quyền (Exclusive)'],
      ),
    })
    const byId = Object.fromEntries(nodes.map((n) => [n.id, n]))
    expect(byId.backend.status).toBe('warn')
    expect(byId.backend.fault).toBe(true)
    expect(byId.backend.reasons_vi).toEqual([REASON_COPY_VI.NON_EXCLUSIVE_BACKEND.short])
    expect([byId.source.status, byId.decoder.status, byId.engine.status, byId.device.status]).toEqual([
      'ok', 'ok', 'ok', 'ok',
    ])
  })

  it('maps decoder and device reason codes accurately', () => {
    expect(reasonCodeToNodeId('PADDING_VIOLATION')).toBe('decoder')
    expect(reasonCodeToNodeId('DOP_MARKER_VIOLATION')).toBe('decoder')
    expect(reasonCodeToNodeId('FORMAT_MISMATCH')).toBe('device')
    expect(reasonCodeToNodeId('WRITE_FAILURES')).toBe('device')
  })
})

describe('LibraryStore 1,200-album and 1,200-track-album pagination (Scenario #8 & Fix #1)', () => {
  it('loads all 1,200 albums across 500-item pages until exhausted', async () => {
    const allAlbums: AlbumDto[] = Array.from({ length: 1200 }, (_, i) => ({
      album_artist: `Nghệ sĩ ${(i % 50) + 1}`,
      album: `Album Số ${String(i + 1).padStart(4, '0')}`,
      year: 1990 + (i % 35),
      track_count: 10,
      cover_id: null,
      dominant_color: '#181d27',
    }))

    const calls: Array<{ offset: number; limit: number }> = []
    const loaded = await fetchAllCatalogPages(async (offset, limit) => {
      calls.push({ offset, limit })
      return allAlbums.slice(offset, offset + limit)
    }, CATALOG_PAGE_SIZE)

    expect(loaded).toHaveLength(1200)
    expect(calls).toEqual([
      { offset: 0, limit: 500 },
      { offset: 500, limit: 500 },
      { offset: 1000, limit: 500 },
    ])

    const spyAlbums = vi
      .spyOn(commands, 'apiLibraryAlbums')
      .mockImplementation(async (offset = 0, limit = 500) => allAlbums.slice(offset, offset + limit))
    const store = new LibraryStore()
    await store.refreshCatalog()
    expect(store.albums).toHaveLength(1200)
    expect(store.albums[0].album).toBe('Album Số 0001')
    expect(store.albums[1199].album).toBe('Album Số 1200')
    spyAlbums.mockRestore()
  })

  it('loads all 1,200 tracks of a large box-set album for detail view and playback queue', async () => {
    const boxAlbum: AlbumDto = {
      album_artist: 'Bach Archive',
      album: 'Complete Edition (1200 Tracks)',
      year: 2025,
      track_count: 1200,
      cover_id: null,
      dominant_color: '#181d27',
    }
    const allTracks = Array.from({ length: 1200 }, (_, i) => ({
      id: i + 1,
      title: `BWV Track ${i + 1}`,
      artist: boxAlbum.album_artist,
      album: boxAlbum.album,
      album_artist: boxAlbum.album_artist,
      track_no: i + 1,
      disc_no: Math.floor(i / 100) + 1,
      duration_ms: 120000,
    })) as unknown as TrackDto[]

    const pageOffsets: number[] = []
    const spyTracks = vi
      .spyOn(commands, 'apiLibraryTracks')
      .mockImplementation(async (_filter, offset = 0, limit = 500) => {
        pageOffsets.push(offset)
        return { total: allTracks.length, offset, limit, items: allTracks.slice(offset, offset + limit) }
      })

    const store = new LibraryStore()
    await store.openAlbumDetail(boxAlbum)
    expect(store.albumDetailTracks).toHaveLength(1200)
    expect(pageOffsets).toEqual([0, 500, 1000])

    const playQueueIds = (await fetchAllAlbumTracks(boxAlbum)).map((t) => t.id)
    expect(playQueueIds).toHaveLength(1200)
    expect(playQueueIds[0]).toBe(1)
    expect(playQueueIds[1199]).toBe(1200)
    spyTracks.mockRestore()
  })
})
