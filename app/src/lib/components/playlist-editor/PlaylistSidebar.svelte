<script lang="ts">
  import { playlistsStore } from '../../stores/playlists.svelte'

  let newName = $state('')
  let renameValue = $state('')
  let editingId = $state<number | null>(null)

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
</script>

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

<style>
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
</style>
