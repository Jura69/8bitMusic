<script lang="ts">
  import { formatDurationMs, type PlaylistItemDto } from '../api/types'
  import { playerStore } from '../stores/player.svelte'
  import { playlistsStore } from '../stores/playlists.svelte'

  let newName = $state('')
  let renameValue = $state('')
  let editingId = $state<number | null>(null)

  const activePlaylist = $derived(
    playlistsStore.playlists.find((p) => p.id === playlistsStore.selectedPlaylistId) ?? null,
  )

  async function handleCreate(e: SubmitEvent): Promise<void> {
    e.preventDefault()
    if (!newName.trim()) return
    await playlistsStore.createPlaylist(newName)
    newName = ''
  }

  function startRename(id: number, currentName: string): void {
    editingId = id
    renameValue = currentName
  }

  async function submitRename(id: number): Promise<void> {
    await playlistsStore.renamePlaylist(id, renameValue)
    editingId = null
  }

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

<section class="playlist-editor" aria-label="Quản lý Playlist">
  <aside class="pl-sidebar">
    <form class="pl-create-form" onsubmit={handleCreate}>
      <input
        type="text"
        class="pl-input"
        placeholder="Tên playlist mới..."
        bind:value={newName}
        aria-label="Tên playlist mới"
      />
      <button type="submit" class="btn-gold">+ Tạo</button>
    </form>

    <div class="pl-list">
      {#each playlistsStore.playlists as pl (pl.id)}
        <div
          class="pl-entry"
          class:pl-active={playlistsStore.selectedPlaylistId === pl.id}
        >
          {#if editingId === pl.id}
            <input
              type="text"
              class="pl-input"
              bind:value={renameValue}
              aria-label="Đổi tên playlist"
            />
            <button type="button" class="btn-sm" onclick={() => void submitRename(pl.id)}>
              Lưu
            </button>
          {:else}
            <button
              type="button"
              class="pl-select-btn"
              onclick={() => void playlistsStore.selectPlaylist(pl.id)}
            >
              {pl.name}
            </button>
            <div class="pl-entry-actions">
              <button
                type="button"
                class="btn-sm"
                onclick={() => startRename(pl.id, pl.name)}
                aria-label={`Đổi tên ${pl.name}`}
              >
                ✎
              </button>
              <button
                type="button"
                class="btn-sm btn-danger"
                onclick={() => void playlistsStore.deletePlaylist(pl.id)}
                aria-label={`Xóa ${pl.name}`}
              >
                ✕
              </button>
            </div>
          {/if}
        </div>
      {/each}
    </div>
  </aside>

  <div class="pl-detail">
    {#if activePlaylist}
      <header class="pl-detail-header">
        <div>
          <h2>{activePlaylist.name}</h2>
          <span class="pl-count">{playlistsStore.items.length} mục</span>
        </div>
        <div class="pl-header-actions">
          <button
            type="button"
            class="btn-gold"
            onclick={() => playEntirePlaylist(0)}
            disabled={playlistsStore.items.length === 0}
          >
            ▶ Phát Playlist
          </button>
          <button
            type="button"
            class="btn-outline"
            onclick={() => void playlistsStore.exportM3u8(activePlaylist.id)}
          >
            ⤓ Xuất M3U8...
          </button>
        </div>
      </header>

      {#if playlistsStore.statusMessage}
        <div class="pl-status">{playlistsStore.statusMessage}</div>
      {/if}

      {#if playlistsStore.items.length === 0}
        <p class="pl-empty">
          Playlist đang trống. Mở thẻ <strong>Bài hát</strong> và nhấn <code>+PL</code> để thêm nhạc.
        </p>
      {:else}
        <div class="pl-items-table">
          {#each playlistsStore.items as item, idx (item.item_id)}
            <div class="pl-item-row">
              <span class="pl-pos">{idx + 1}</span>
              <div class="pl-item-meta">
                <span class="pl-item-title">
                  {item.title}
                  {#if item.missing}
                    <span class="pl-missing">[Mất file]</span>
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
                  aria-label={`Phát từ ${item.title}`}
                >
                  ▶
                </button>
                <button
                  type="button"
                  class="btn-sm"
                  onclick={() => moveUp(item)}
                  disabled={idx === 0}
                  aria-label="Chuyển lên"
                >
                  ↑
                </button>
                <button
                  type="button"
                  class="btn-sm"
                  onclick={() => moveDown(item)}
                  disabled={idx + 1 === playlistsStore.items.length}
                  aria-label="Chuyển xuống"
                >
                  ↓
                </button>
                <button
                  type="button"
                  class="btn-sm btn-danger"
                  onclick={() => void playlistsStore.removeItem(item.item_id)}
                  aria-label={`Gỡ ${item.title} khỏi playlist`}
                >
                  ✕
                </button>
              </div>
            </div>
          {/each}
        </div>
      {/if}
    {:else}
      <p class="pl-empty">Chọn hoặc tạo một playlist ở cột bên trái.</p>
    {/if}
  </div>
</section>

<style>
  .playlist-editor {
    display: grid;
    grid-template-columns: 280px 1fr;
    height: 100%;
    min-height: 0;
  }

  .pl-sidebar {
    border-right: 1px solid var(--border-hairline);
    padding: 14px;
    background: var(--bg-panel);
    display: flex;
    flex-direction: column;
    gap: 12px;
    overflow-y: auto;
  }

  .pl-create-form {
    display: flex;
    gap: 6px;
  }

  .pl-input {
    flex: 1;
    background: var(--bg-elevated);
    color: var(--text-primary);
    border: 1px solid var(--border-hairline);
    border-radius: 4px;
    padding: 6px 8px;
    font-size: 13px;
  }

  .pl-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .pl-entry {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 6px 8px;
    border-radius: 4px;
    background: var(--bg-surface);
    border: 1px solid transparent;
  }

  .pl-active {
    border-color: var(--accent-gold);
  }

  .pl-select-btn {
    flex: 1;
    background: transparent;
    border: none;
    color: var(--text-primary);
    text-align: left;
    cursor: pointer;
    font-size: 13px;
  }

  .pl-entry-actions {
    display: flex;
    gap: 4px;
  }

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

  .pl-detail-header h2 {
    margin: 0;
    font-size: 18px;
    color: var(--text-primary);
  }

  .pl-count {
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--text-secondary);
  }

  .pl-header-actions {
    display: flex;
    gap: 8px;
  }

  .pl-status {
    background: var(--bg-surface);
    border-left: 3px solid var(--accent-gold);
    padding: 6px 10px;
    font-size: 12px;
    color: var(--text-primary);
  }

  .pl-items-table {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .pl-item-row {
    display: grid;
    grid-template-columns: 36px 1fr 64px auto;
    align-items: center;
    gap: 10px;
    padding: 7px 10px;
    background: var(--bg-surface);
    border: 1px solid var(--border-hairline);
    border-radius: 4px;
  }

  .pl-pos,
  .pl-dur {
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--text-secondary);
  }

  .pl-item-meta {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .pl-item-title {
    color: var(--text-primary);
    font-size: 13px;
  }

  .pl-item-sub {
    color: var(--text-secondary);
    font-size: 11.5px;
  }

  .pl-missing {
    color: var(--badge-err-fg);
    font-size: 11px;
    margin-left: 6px;
  }

  .pl-item-controls {
    display: flex;
    gap: 4px;
  }

  .btn-gold {
    background: var(--accent-gold);
    color: #0b0d11;
    border: 1px solid var(--accent-gold);
    border-radius: 4px;
    padding: 6px 12px;
    font-weight: 600;
    font-size: 12.5px;
    cursor: pointer;
  }

  .btn-outline {
    background: var(--bg-elevated);
    color: var(--text-primary);
    border: 1px solid var(--border-hairline);
    border-radius: 4px;
    padding: 6px 12px;
    font-size: 12.5px;
    cursor: pointer;
  }

  .btn-sm {
    background: var(--bg-elevated);
    color: var(--text-primary);
    border: 1px solid var(--border-hairline);
    border-radius: 3px;
    padding: 2px 6px;
    font-size: 11.5px;
    cursor: pointer;
  }

  .btn-danger {
    color: var(--badge-err-fg);
  }

  .pl-empty {
    color: var(--text-secondary);
    font-size: 13px;
  }
</style>
