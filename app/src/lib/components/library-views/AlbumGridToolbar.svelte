<script lang="ts">
  import { ALBUM_FILTERS, ALBUM_SORTS, type AlbumFilter, type AlbumSort } from '../../api/album-sort-filter'
  import { LIBRARY_COPY_VI as COPY } from '../../api/copy/library-copy-vi'
  import { uiPrefsStore } from '../../stores/ui-prefs.svelte'
  import InfoTip from '../ui/InfoTip.svelte'

  interface Props {
    count: number
  }

  let { count }: Props = $props()

  const SORT_LABELS: Record<AlbumSort, string> = {
    name: COPY.sortName,
    artist: COPY.sortArtist,
    year: COPY.sortYear,
    recent: COPY.sortRecent,
  }
  const FILTER_LABELS: Record<AlbumFilter, string> = {
    all: COPY.filterAll,
    hires: COPY.filterHiRes,
    dsd: COPY.filterDsd,
    lossy: COPY.filterLossy,
  }
</script>

<header class="toolbar">
  <h2>
    {COPY.albumsTitle}
    <span class="count">{count}</span>
  </h2>
  <div class="controls">
    <div class="chips" role="group" aria-label={COPY.filterAll}>
      {#each ALBUM_FILTERS as f (f)}
        <button
          type="button"
          class="chip"
          aria-pressed={uiPrefsStore.albumFilter === f}
          onclick={() => uiPrefsStore.setAlbumFilter(f)}
        >
          {FILTER_LABELS[f]}
        </button>
      {/each}
      <InfoTip text={COPY.filterInfo} placement="down" />
    </div>
    <label class="sort">
      <span>{COPY.sortLabel}</span>
      <select
        value={uiPrefsStore.albumSort}
        onchange={(e) => uiPrefsStore.setAlbumSort((e.currentTarget as HTMLSelectElement).value as AlbumSort)}
      >
        {#each ALBUM_SORTS as s (s)}
          <option value={s}>{SORT_LABELS[s]}</option>
        {/each}
      </select>
    </label>
  </div>
</header>

<style>
  .toolbar {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
    margin-bottom: 14px;
  }
  h2 {
    display: flex;
    align-items: baseline;
    gap: 8px;
    margin: 0;
    font-family: var(--font-display);
    font-size: 18px;
    color: var(--text-primary);
  }
  .count {
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--text-muted);
  }
  .controls {
    display: flex;
    align-items: center;
    gap: 14px;
    flex-wrap: wrap;
  }
  .chips {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .chip {
    padding: 4px 10px;
    border-radius: 12px;
    border: 1px solid var(--border-hairline);
    background: var(--bg-surface);
    color: var(--text-secondary);
    font-size: 12px;
    cursor: pointer;
  }
  .chip[aria-pressed='true'] {
    border-color: var(--accent-gold);
    color: var(--accent-gold);
    font-weight: 600;
  }
  .sort {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    color: var(--text-secondary);
  }
  select {
    padding: 4px 8px;
    border-radius: 4px;
    border: 1px solid var(--border-hairline);
    background: var(--bg-chassis);
    color: var(--text-primary);
  }
  .chip:focus-visible,
  select:focus-visible {
    outline: 2px solid var(--accent-gold);
    outline-offset: 2px;
  }
</style>
