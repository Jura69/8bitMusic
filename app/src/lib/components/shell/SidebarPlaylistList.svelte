<script lang="ts">
  import { tick } from 'svelte'
  import { isPlaylistNavActive } from '../../api/app-nav-logic'
  import { COMMON_COPY_VI } from '../../api/copy/common-copy-vi'
  import { LIBRARY_COPY_VI } from '../../api/copy/library-copy-vi'
  import { libraryStore } from '../../stores/library.svelte'
  import { playlistsStore } from '../../stores/playlists.svelte'
  import Icon from '../ui/Icon.svelte'

  interface Props {
    creating: boolean
    onCreateDone: () => void
  }

  let { creating, onCreateDone }: Props = $props()

  let newName = $state('')
  let renameValue = $state('')
  let renamingId = $state<number | null>(null)
  let menuId = $state<number | null>(null)
  let confirmDeleteId = $state<number | null>(null)
  let createInput = $state<HTMLInputElement | null>(null)
  let renameInput = $state<HTMLInputElement | null>(null)

  $effect(() => {
    if (creating) void tick().then(() => createInput?.focus())
  })

  async function openPlaylist(id: number): Promise<void> {
    menuId = null
    await playlistsStore.selectPlaylist(id)
    libraryStore.activeView = 'playlist'
  }

  async function submitCreate(): Promise<void> {
    const name = newName.trim()
    newName = ''
    onCreateDone()
    if (!name) return
    const id = await playlistsStore.createPlaylist(name)
    if (id !== null) libraryStore.activeView = 'playlist'
  }

  function handleCreateKey(e: KeyboardEvent): void {
    if (e.key === 'Enter') {
      e.preventDefault()
      void submitCreate()
    } else if (e.key === 'Escape') {
      e.preventDefault()
      e.stopPropagation()
      newName = ''
      onCreateDone()
    }
  }

  async function startRename(id: number, current: string): Promise<void> {
    menuId = null
    renamingId = id
    renameValue = current
    await tick()
    renameInput?.select()
  }

  async function submitRename(id: number): Promise<void> {
    if (renamingId !== id) return
    const value = renameValue.trim()
    renamingId = null
    if (value) await playlistsStore.renamePlaylist(id, value)
  }

  function handleRenameKey(e: KeyboardEvent, id: number): void {
    if (e.key === 'Enter') {
      e.preventDefault()
      void submitRename(id)
    } else if (e.key === 'Escape') {
      e.preventDefault()
      e.stopPropagation()
      renamingId = null
    }
  }

  async function confirmDelete(id: number): Promise<void> {
    confirmDeleteId = null
    const wasOpen = playlistsStore.selectedPlaylistId === id && libraryStore.activeView === 'playlist'
    await playlistsStore.deletePlaylist(id)
    if (wasOpen) libraryStore.activeView = 'tracks'
  }

  function handleMenuKey(e: KeyboardEvent): void {
    if (e.key === 'Escape') {
      e.stopPropagation()
      menuId = null
      confirmDeleteId = null
    }
  }
</script>

<div class="pl-list" role="presentation" onkeydown={handleMenuKey}>
  {#if creating}
    <input
      bind:this={createInput}
      bind:value={newName}
      class="pl-input"
      type="text"
      placeholder={LIBRARY_COPY_VI.newPlaylistPlaceholder}
      aria-label={LIBRARY_COPY_VI.newPlaylistPlaceholder}
      onkeydown={handleCreateKey}
      onblur={() => void submitCreate()}
    />
  {/if}

  {#each playlistsStore.playlists as pl (pl.id)}
    <div class="pl-row" class:pl-active={isPlaylistNavActive(pl.id, playlistsStore.selectedPlaylistId, libraryStore.activeView)}>
      {#if renamingId === pl.id}
        <input
          bind:this={renameInput}
          bind:value={renameValue}
          class="pl-input"
          type="text"
          aria-label={LIBRARY_COPY_VI.playlistRename}
          onkeydown={(e) => handleRenameKey(e, pl.id)}
          onblur={() => void submitRename(pl.id)}
        />
      {:else}
        <button type="button" class="pl-name" onclick={() => void openPlaylist(pl.id)}>
          <Icon name="playlist" size={14} />
          <span>{pl.name}</span>
        </button>
        <button
          type="button"
          class="pl-more"
          aria-label={LIBRARY_COPY_VI.playlistMenuAria(pl.name)}
          aria-expanded={menuId === pl.id}
          onclick={() => {
            menuId = menuId === pl.id ? null : pl.id
            confirmDeleteId = null
          }}
        >
          <Icon name="more" size={14} />
        </button>
      {/if}
    </div>

    {#if menuId === pl.id}
      <div class="pl-menu" role="menu">
        {#if confirmDeleteId === pl.id}
          <p class="pl-confirm">{LIBRARY_COPY_VI.playlistDeleteConfirm(pl.name)}</p>
          <div class="pl-confirm-actions">
            <button type="button" class="pl-danger" onclick={() => void confirmDelete(pl.id)}>
              {LIBRARY_COPY_VI.playlistDelete}
            </button>
            <button type="button" class="pl-menu-item" onclick={() => (confirmDeleteId = null)}>
              {COMMON_COPY_VI.cancel}
            </button>
          </div>
        {:else}
          <button type="button" role="menuitem" class="pl-menu-item" onclick={() => void startRename(pl.id, pl.name)}>
            {LIBRARY_COPY_VI.playlistRename}
          </button>
          <button
            type="button"
            role="menuitem"
            class="pl-menu-item"
            onclick={() => {
              menuId = null
              void playlistsStore.exportM3u8(pl.id)
            }}
          >
            {LIBRARY_COPY_VI.playlistExport}
          </button>
          <hr class="pl-menu-sep" />
          <button type="button" role="menuitem" class="pl-menu-item pl-danger-text" onclick={() => (confirmDeleteId = pl.id)}>
            {LIBRARY_COPY_VI.playlistDelete}
          </button>
        {/if}
      </div>
    {/if}
  {:else}
    {#if !creating}
      <p class="pl-empty">{LIBRARY_COPY_VI.noPlaylists}</p>
    {/if}
  {/each}
</div>

<style>
  .pl-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-height: 0;
    overflow-y: auto;
  }
  .pl-row {
    display: flex;
    align-items: center;
    border-radius: 4px;
  }
  .pl-row:hover {
    background: var(--bg-surface);
  }
  .pl-active {
    background: var(--bg-surface);
  }
  .pl-active .pl-name {
    color: var(--accent-gold);
    font-weight: 600;
  }
  .pl-name {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    background: transparent;
    border: none;
    color: var(--text-secondary);
    font-size: 13px;
    text-align: left;
    cursor: pointer;
  }
  .pl-name span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pl-more {
    display: inline-flex;
    padding: 4px 6px;
    background: transparent;
    border: none;
    color: var(--text-muted);
    cursor: pointer;
    opacity: 0;
  }
  .pl-row:hover .pl-more,
  .pl-more:focus-visible,
  .pl-more[aria-expanded='true'] {
    opacity: 1;
  }
  .pl-name:focus-visible,
  .pl-more:focus-visible,
  .pl-menu-item:focus-visible,
  .pl-danger:focus-visible {
    outline: 2px solid var(--accent-gold);
    outline-offset: 1px;
  }
  .pl-input {
    margin: 2px 0;
    padding: 5px 8px;
    border-radius: 4px;
    border: 1px solid var(--accent-gold);
    background: var(--bg-chassis);
    color: var(--text-primary);
    font-size: 13px;
  }
  .pl-menu {
    margin: 2px 0 6px 18px;
    padding: 4px;
    border: 1px solid var(--border-hairline);
    border-radius: 4px;
    background: var(--bg-surface);
    display: flex;
    flex-direction: column;
  }
  .pl-menu-item {
    padding: 5px 8px;
    background: transparent;
    border: none;
    color: var(--text-primary);
    font-size: 12.5px;
    text-align: left;
    cursor: pointer;
    border-radius: 3px;
  }
  .pl-menu-item:hover {
    background: var(--bg-elevated);
  }
  .pl-menu-sep {
    width: 100%;
    border: none;
    border-top: 1px solid var(--border-hairline);
    margin: 3px 0;
  }
  .pl-danger-text {
    color: var(--badge-err-fg);
  }
  .pl-confirm {
    margin: 4px 6px;
    font-size: 12.5px;
    color: var(--text-primary);
  }
  .pl-confirm-actions {
    display: flex;
    gap: 6px;
    padding: 0 4px 4px;
  }
  .pl-danger {
    padding: 4px 10px;
    border-radius: 3px;
    border: 1px solid var(--badge-err-fg);
    background: var(--badge-err-bg);
    color: var(--badge-err-fg);
    font-size: 12px;
    cursor: pointer;
  }
  .pl-empty {
    margin: 4px 10px;
    font-size: 12px;
    color: var(--text-muted);
  }
</style>
