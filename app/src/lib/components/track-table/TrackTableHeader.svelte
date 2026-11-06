<script lang="ts">
  import { LIBRARY_COPY_VI as COPY } from '../../api/copy/library-copy-vi'
  import { libraryStore } from '../../stores/library.svelte'

  interface Props {
    isSearchMode: boolean
    itemCount: number
  }

  let { isSearchMode, itemCount }: Props = $props()
</script>

<div class="table-toolbar">
  <div class="toolbar-left">
    {#if isSearchMode}
      <span class="toolbar-title">
        {COPY.searchResultsTitle(libraryStore.searchQuery)}
        <span class="toolbar-count">{itemCount}</span>
      </span>
    {:else if libraryStore.filter}
      <span class="toolbar-title">
        {COPY.filteringTitle(libraryStore.filter.album ?? libraryStore.filter.artist ?? '')}
        <span class="toolbar-count">{itemCount}</span>
      </span>
      <button
        type="button"
        class="btn-clear-filter"
        onclick={() => void libraryStore.setFilter(null)}
      >
        {COPY.clearFilter}
      </button>
    {:else}
      <span class="toolbar-title">
        {COPY.tracksTitle}
        <span class="toolbar-count">{itemCount}</span>
      </span>
    {/if}
  </div>
</div>

<div class="table-header" role="row">
  <span class="col-no">#</span>
  <span class="col-cover">{COPY.colCover}</span>
  <span class="col-title">{COPY.colTitle}</span>
  <span class="col-artist">{COPY.colArtist}</span>
  <span class="col-album">{COPY.colAlbum}</span>
  <span class="col-spec">{COPY.colFormat}</span>
  <span class="col-dur">{COPY.colDuration}</span>
  <span class="col-act"></span>
</div>

<style>
  .toolbar-count {
    margin-left: 6px;
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--text-muted);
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

  .table-header {
    display: grid;
    grid-template-columns: 44px 36px 1.6fr 1.1fr 1.1fr 195px 76px 86px;
    align-items: center;
    gap: 10px;
    padding: 0 16px;
    box-sizing: border-box;
    height: 32px;
    background: var(--bg-panel);
    border-bottom: 1px solid var(--border-hairline);
    font-size: 11.5px;
    color: var(--text-secondary);
  }
  .table-header > span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  @media (max-width: 1000px) {
    .table-header {
      grid-template-columns: 36px 1.6fr 1fr 130px 56px 56px;
    }
    .table-header > .col-cover,
    .table-header > .col-album {
      display: none;
    }
  }
</style>
