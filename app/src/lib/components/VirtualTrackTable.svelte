<script lang="ts">
  import { LIBRARY_COPY_VI } from '../api/copy/library-copy-vi'
  import Icon from './ui/Icon.svelte'
  import {
    Virtualizer,
    elementScroll,
    observeElementOffset,
    observeElementRect,
    type VirtualItem,
  } from '@tanstack/virtual-core'
  import type { TrackDto } from '../api/types'
  import { libraryStore } from '../stores/library.svelte'
  import { playerStore } from '../stores/player.svelte'
  import { playlistsStore } from '../stores/playlists.svelte'
  import TrackTableHeader from './track-table/TrackTableHeader.svelte'
  import TrackTableRow from './track-table/TrackTableRow.svelte'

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
  <TrackTableHeader {isSearchMode} {itemCount} />

  <div
    bind:this={scrollEl}
    class="virtual-scroll-viewport"
    onscroll={() => syncVirtualizer()}
    role="grid"
    aria-rowcount={itemCount}
  >
    {#if itemCount === 0}
      <div class="empty-state">
        <p>{LIBRARY_COPY_VI.emptyTracks}</p>
        <button type="button" class="empty-action" onclick={() => void libraryStore.addFolder()}>
          <Icon name="folder" size={14} />
          {LIBRARY_COPY_VI.addFolder}
        </button>
      </div>
    {:else}
      <div class="virtual-inner" style={`height: ${totalSize}px;`}>
        {#each virtualItems as vRow (vRow.key)}
          <TrackTableRow
            track={resolveRow(vRow.index)}
            rowIndex={vRow.index}
            startPx={vRow.start}
            rowHeight={ROW_HEIGHT}
            onPlay={handlePlayTrack}
            onAddToPlaylist={handleAddToActivePlaylist}
          />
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

  .empty-state {
    padding: 40px 20px;
    text-align: center;
    color: var(--text-secondary);
  }
  .empty-action {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 7px 14px;
    border-radius: 4px;
    border: 1px solid var(--accent-gold);
    background: var(--accent-gold);
    color: #0b0d11;
    font-weight: 600;
    cursor: pointer;
  }
</style>
