<script lang="ts">
  import { LIBRARY_COPY_VI } from '../../api/copy/library-copy-vi'
  import { formatDurationMs, type PlaylistItemDto } from '../../api/types'
  import { playerStore } from '../../stores/player.svelte'
  import { playlistsStore } from '../../stores/playlists.svelte'
  import Icon from '../ui/Icon.svelte'
  import InfoTip from '../ui/InfoTip.svelte'

  const activePlaylist = $derived(
    playlistsStore.playlists.find((p) => p.id === playlistsStore.selectedPlaylistId) ?? null,
  )

  function playEntirePlaylist(startIdx = 0): void {
    const validIds = playlistsStore.items
      .map((item) => item.track_id)
      .filter((id): id is number => id !== null)
    if (validIds.length > 0) {
      void playerStore.loadAndPlay(validIds, Math.min(startIdx, validIds.length - 1))
    }
  }

  function moveUp(item: PlaylistItemDto): void {
    if (item.position > 0) {
      void playlistsStore.moveItem(item.item_id, item.position - 1)
    }
  }

  function moveDown(item: PlaylistItemDto): void {
    if (item.position + 1 < playlistsStore.items.length) {
      void playlistsStore.moveItem(item.item_id, item.position + 1)
    }
  }
</script>

<div class="pl-detail">
  {#if activePlaylist}
    <header class="pl-detail-header">
      <div>
        <h2>{activePlaylist.name}</h2>
        <span class="pl-count">{LIBRARY_COPY_VI.trackCount(playlistsStore.items.length)}</span>
      </div>
      <div class="pl-header-actions">
        <button
          type="button"
          class="btn-gold"
          onclick={() => playEntirePlaylist(0)}
          disabled={playlistsStore.items.length === 0}
        >
          <Icon name="play" size={13} />
          {LIBRARY_COPY_VI.playPlaylist}
        </button>
        <button
          type="button"
          class="btn-outline"
          onclick={() => void playlistsStore.exportM3u8(activePlaylist.id)}
        >
          {LIBRARY_COPY_VI.playlistExport}
        </button>
      </div>
    </header>

    {#if playlistsStore.statusMessage}
      <div class="pl-status">{playlistsStore.statusMessage}</div>
    {/if}

    {#if playlistsStore.items.length === 0}
      <p class="pl-empty">{LIBRARY_COPY_VI.emptyPlaylist}</p>
    {:else}
      <div class="pl-items-table">
        {#each playlistsStore.items as item, idx (item.item_id)}
          <div class="pl-item-row">
            <span class="pl-pos">{idx + 1}</span>
            <div class="pl-item-meta">
              <span class="pl-item-title">
                {item.title}
                {#if item.missing}
                  <span class="pl-missing">
                    {LIBRARY_COPY_VI.missingFile}
                    <InfoTip text={LIBRARY_COPY_VI.missingFileInfo} />
                  </span>
                {/if}
              </span>
              <span class="pl-item-sub">{item.artist || '—'} • {item.album || '—'}</span>
            </div>
            <span class="pl-dur">{formatDurationMs(item.duration_ms)}</span>
            <div class="pl-item-controls">
              <button
                type="button"
                class="btn-sm"
                onclick={() => playEntirePlaylist(idx)}
                disabled={item.track_id === null}
                aria-label={LIBRARY_COPY_VI.playFromAria(item.title)}
              >
                <Icon name="play" size={12} />
              </button>
              <button
                type="button"
                class="btn-sm"
                onclick={() => moveUp(item)}
                disabled={idx === 0}
                aria-label={LIBRARY_COPY_VI.moveUpAria}
              >
                ↑
              </button>
              <button
                type="button"
                class="btn-sm"
                onclick={() => moveDown(item)}
                disabled={idx + 1 === playlistsStore.items.length}
                aria-label={LIBRARY_COPY_VI.moveDownAria}
              >
                ↓
              </button>
              <button
                type="button"
                class="btn-sm btn-danger"
                onclick={() => void playlistsStore.removeItem(item.item_id)}
                aria-label={LIBRARY_COPY_VI.removeFromPlaylistAria(item.title)}
              >
                <Icon name="close" size={12} />
              </button>
            </div>
          </div>
        {/each}
      </div>
    {/if}
  {:else}
    <p class="pl-empty">{LIBRARY_COPY_VI.noPlaylistSelected}</p>
  {/if}
</div>

<style>
  .pl-detail {
    padding: 16px 20px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .pl-detail-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    border-bottom: 1px solid var(--border-hairline);
    padding-bottom: 10px;
  }
  .pl-detail-header h2 { margin: 0; font-size: 18px; color: var(--text-primary); }
  .pl-count { font-family: var(--font-mono); font-size: 12px; color: var(--text-secondary); }
  .pl-header-actions { display: flex; gap: 8px; }
  .pl-status { background: var(--bg-surface); border-left: 3px solid var(--accent-gold); padding: 6px 10px; font-size: 12px; color: var(--text-primary); }
  .pl-items-table { display: flex; flex-direction: column; gap: 4px; }
  .pl-item-row { display: grid; grid-template-columns: 36px 1fr 64px auto; align-items: center; gap: 10px; padding: 7px 10px; background: var(--bg-surface); border: 1px solid var(--border-hairline); border-radius: 4px; }
  .pl-pos, .pl-dur { font-family: var(--font-mono); font-size: 12px; color: var(--text-secondary); }
  .pl-item-meta { display: flex; flex-direction: column; min-width: 0; }
  .pl-item-title { color: var(--text-primary); font-size: 13px; }
  .pl-item-sub { color: var(--text-secondary); font-size: 11.5px; }
  .pl-missing { display: inline-flex; align-items: center; color: var(--badge-err-fg); font-size: 11px; margin-left: 6px; }
  .pl-item-controls { display: flex; gap: 4px; }
  .btn-gold { display: inline-flex; align-items: center; gap: 6px; background: var(--accent-gold); color: #0b0d11; border: 1px solid var(--accent-gold); border-radius: 4px; padding: 6px 12px; font-weight: 600; font-size: 12.5px; cursor: pointer; }
  .btn-outline { background: var(--bg-elevated); color: var(--text-primary); border: 1px solid var(--border-hairline); border-radius: 4px; padding: 6px 12px; font-size: 12.5px; cursor: pointer; }
  .btn-sm { display: inline-flex; align-items: center; background: var(--bg-elevated); color: var(--text-primary); border: 1px solid var(--border-hairline); border-radius: 3px; padding: 2px 6px; font-size: 11.5px; cursor: pointer; }
  .btn-danger { color: var(--badge-err-fg); }
  .pl-empty { color: var(--text-secondary); font-size: 13px; }
</style>
