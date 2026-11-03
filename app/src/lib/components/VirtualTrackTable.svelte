<script lang="ts">
  import {
    Virtualizer,
    elementScroll,
    observeElementOffset,
    observeElementRect,
    type VirtualItem,
  } from '@tanstack/virtual-core'
  import { formatDurationMs, type TrackDto } from '../api/types'
  import { libraryStore } from '../stores/library.svelte'
  import { playerStore } from '../stores/player.svelte'
  import { playlistsStore } from '../stores/playlists.svelte'

  export const ROW_HEIGHT = 36

  let scrollEl = $state<HTMLDivElement | null>(null)
  let virtualItems = $state<VirtualItem[]>([])
  let totalSize = $state(0)

  const isSearchMode = $derived(libraryStore.searchQuery.trim().length > 0)
  const itemCount = $derived(
    isSearchMode ? libraryStore.searchResults.length : libraryStore.totalTracks,
  )

  let virtualizer: Virtualizer<HTMLDivElement, Element> | null = null

  function syncVirtualizer(): void {
    if (!virtualizer) return
    virtualItems = virtualizer.getVirtualItems()
    totalSize = virtualizer.getTotalSize()
    if (!isSearchMode && virtualItems.length > 0) {
      const first = virtualItems[0].index
      const last = virtualItems[virtualItems.length - 1].index
      libraryStore.ensureRangeLoaded(first, last)
    }
  }

  $effect(() => {
    const count = itemCount
    const el = scrollEl
    if (!el) return

    if (!virtualizer) {
      virtualizer = new Virtualizer<HTMLDivElement, Element>({
        count,
        getScrollElement: () => scrollEl,
        estimateSize: () => ROW_HEIGHT,
        overscan: 12,
        observeElementRect,
        observeElementOffset,
        scrollToFn: elementScroll,
        onChange: () => syncVirtualizer(),
      })
      virtualizer._didMount()
    }
    virtualizer.setOptions({
      ...virtualizer.options,
      count,
      getScrollElement: () => scrollEl,
      estimateSize: () => ROW_HEIGHT,
      overscan: 12,
      observeElementRect,
      observeElementOffset,
      scrollToFn: elementScroll,
      onChange: () => syncVirtualizer(),
    })
    virtualizer._willUpdate()
    syncVirtualizer()
  })

  function resolveRow(index: number): TrackDto | undefined {
    if (isSearchMode) {
      return libraryStore.searchResults[index]
    }
    return libraryStore.getTrackAt(index)
  }

  function handlePlayTrack(track: TrackDto, rowIndex: number): void {
    if (isSearchMode) {
      const ids = libraryStore.searchResults.map((t) => t.id)
      void playerStore.loadAndPlay(ids, rowIndex)
      return
    }
    const loadedIds = libraryStore.loadedTrackIds()
    const pos = loadedIds.indexOf(track.id)
    if (pos >= 0) {
      void playerStore.loadAndPlay(loadedIds, pos)
    } else {
      void playerStore.loadAndPlay([track.id], 0)
    }
  }

  function handleAddToActivePlaylist(track: TrackDto): void {
    const pid = playlistsStore.selectedPlaylistId
    if (pid !== null) {
      void playlistsStore.addTracks(pid, [track.id])
    }
  }
</script>

<section class="track-table-view" aria-label="Danh sách bài hát">
  <div class="table-toolbar">
    <div class="toolbar-left">
      {#if isSearchMode}
        <span class="toolbar-title">
          Kết quả tìm kiếm cho "{libraryStore.searchQuery}" ({itemCount} bài)
        </span>
      {:else if libraryStore.filter}
        <span class="toolbar-title">
          Đang lọc: {libraryStore.filter.album ?? libraryStore.filter.artist} ({itemCount} bài)
        </span>
        <button
          type="button"
          class="btn-clear-filter"
          onclick={() => void libraryStore.setFilter(null)}
        >
          Bỏ lọc ✕
        </button>
      {:else}
        <span class="toolbar-title">Toàn bộ bài hát ({itemCount} bài)</span>
      {/if}
    </div>
  </div>

  <div class="table-header" role="row">
    <span class="col-no">#</span>
    <span class="col-title">TIÊU ĐỀ</span>
    <span class="col-artist">NGHỆ SĨ</span>
    <span class="col-album">ALBUM</span>
    <span class="col-spec">ĐỊNH DẠNG (MEASURED)</span>
    <span class="col-dur">THỜI GIAN</span>
    <span class="col-act">THAO TÁC</span>
  </div>

  <div
    bind:this={scrollEl}
    class="virtual-scroll-viewport"
    onscroll={() => syncVirtualizer()}
    role="grid"
    aria-rowcount={itemCount}
  >
    {#if itemCount === 0}
      <div class="empty-state">
        Chưa có bài hát nào. Hãy mở mục <strong>Cài đặt & DAC</strong> để thêm thư mục nhạc.
      </div>
    {:else}
      <div class="virtual-inner" style={`height: ${totalSize}px;`}>
        {#each virtualItems as vRow (vRow.key)}
          {@const track = resolveRow(vRow.index)}
          <div
            class="virtual-row"
            class:row-playing={track && playerStore.trackId === track.id}
            style={`transform: translateY(${vRow.start}px); height: ${ROW_HEIGHT}px;`}
            role="row"
            aria-rowindex={vRow.index + 1}
          >
            {#if track}
              <span class="col-no">{track.track_no ?? vRow.index + 1}</span>
              <span class="col-title" title={track.title}>
                {track.title}
                {#if track.spec_mismatch}
                  <span class="spec-flag" title="Header khai báo sai lệch với luồng âm thanh thực">
                    ⚠
                  </span>
                {/if}
                {#if track.missing}
                  <span class="missing-flag" title="Không tìm thấy tệp trên ổ đĩa">[Mất file]</span>
                {/if}
              </span>
              <span class="col-artist" title={track.artist}>{track.artist || '—'}</span>
              <span class="col-album" title={track.album}>{track.album || '—'}</span>
              <span class="col-spec">{track.format_label}</span>
              <span class="col-dur">{formatDurationMs(track.duration_ms)}</span>
              <span class="col-act">
                <button
                  type="button"
                  class="row-btn"
                  onclick={() => handlePlayTrack(track, vRow.index)}
                  aria-label={`Phát ${track.title}`}
                >
                  ▶
                </button>
                {#if playlistsStore.selectedPlaylistId !== null}
                  <button
                    type="button"
                    class="row-btn"
                    onclick={() => handleAddToActivePlaylist(track)}
                    title="Thêm vào playlist đang chọn"
                    aria-label={`Thêm ${track.title} vào playlist`}
                  >
                    +PL
                  </button>
                {/if}
              </span>
            {:else}
              <span class="col-no">{vRow.index + 1}</span>
              <span class="col-title loading-cell">Đang tải trang dữ liệu...</span>
            {/if}
          </div>
        {/each}
      </div>
    {/if}
  </div>
</section>

<style>
  .track-table-view {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .table-toolbar {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 8px 16px;
    border-bottom: 1px solid var(--border-hairline);
    background: var(--bg-panel);
  }

  .toolbar-left {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .toolbar-title {
    font-family: var(--font-display);
    font-size: 13px;
    color: var(--text-primary);
    letter-spacing: 0.04em;
  }

  .btn-clear-filter {
    background: var(--bg-elevated);
    color: var(--accent-gold);
    border: 1px solid var(--border-hairline);
    border-radius: 3px;
    padding: 2px 8px;
    font-size: 11.5px;
    cursor: pointer;
  }

  .table-header,
  .virtual-row {
    display: grid;
    grid-template-columns: 48px 1.6fr 1.1fr 1.1fr 195px 76px 86px;
    align-items: center;
    gap: 10px;
    padding: 0 16px;
    box-sizing: border-box;
  }

  .table-header {
    height: 32px;
    background: var(--bg-panel);
    border-bottom: 1px solid var(--border-hairline);
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--text-secondary);
    letter-spacing: 0.05em;
  }

  .virtual-scroll-viewport {
    flex: 1;
    overflow-y: auto;
    position: relative;
    min-height: 0;
  }

  .virtual-inner {
    position: relative;
    width: 100%;
  }

  .virtual-row {
    position: absolute;
    top: 0;
    left: 0;
    width: 100%;
    border-bottom: 1px solid rgba(38, 47, 63, 0.55);
    font-size: 13px;
    color: var(--text-primary);
  }

  .virtual-row:hover {
    background: var(--bg-elevated);
  }

  .row-playing {
    background: rgba(224, 159, 90, 0.14);
    color: var(--accent-gold);
  }

  .col-no,
  .col-spec,
  .col-dur {
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--text-secondary);
  }

  .col-title,
  .col-artist,
  .col-album {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .spec-flag {
    color: var(--badge-warn-fg);
    margin-left: 4px;
  }

  .missing-flag {
    color: var(--badge-err-fg);
    font-size: 11px;
    margin-left: 4px;
  }

  .col-act {
    display: flex;
    gap: 4px;
  }

  .row-btn {
    background: var(--bg-surface);
    color: var(--text-primary);
    border: 1px solid var(--border-hairline);
    border-radius: 3px;
    padding: 2px 7px;
    font-size: 11px;
    cursor: pointer;
  }

  .empty-state {
    padding: 40px 20px;
    text-align: center;
    color: var(--text-secondary);
  }
</style>
