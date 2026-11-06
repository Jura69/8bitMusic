<script lang="ts">
  import { isNavActive, type SidebarNavId } from '../../api/app-nav-logic'
  import { LIBRARY_COPY_VI } from '../../api/copy/library-copy-vi'
  import type { IconName } from '../../api/icon-paths'
  import { libraryStore } from '../../stores/library.svelte'
  import Icon from '../ui/Icon.svelte'
  import SidebarPlaylistList from './SidebarPlaylistList.svelte'

  let creating = $state(false)

  const libraryItems: { id: SidebarNavId; label: string; icon: IconName; count: () => number }[] = [
    { id: 'tracks', label: LIBRARY_COPY_VI.navTracks, icon: 'music', count: () => libraryStore.totalTracks },
    { id: 'albums', label: LIBRARY_COPY_VI.navAlbums, icon: 'album', count: () => libraryStore.albums.length },
    { id: 'artists', label: LIBRARY_COPY_VI.navArtists, icon: 'artist', count: () => libraryStore.artists.length },
  ]
</script>

<nav class="sidebar" aria-label={LIBRARY_COPY_VI.navAria}>
  <h2 class="group-title">{LIBRARY_COPY_VI.groupLibrary}</h2>
  {#each libraryItems as item (item.id)}
    <button
      type="button"
      class="nav-btn"
      class:nav-active={isNavActive(item.id, libraryStore.activeView, libraryStore.albumReturnView)}
      aria-current={isNavActive(item.id, libraryStore.activeView, libraryStore.albumReturnView) ? 'page' : undefined}
      onclick={() => (libraryStore.activeView = item.id)}
    >
      <Icon name={item.icon} size={15} />
      <span class="nav-label">{item.label}</span>
      <span class="nav-count">{item.count()}</span>
    </button>
  {/each}

  <div class="group-header">
    <h2 class="group-title">{LIBRARY_COPY_VI.groupPlaylists}</h2>
    <button
      type="button"
      class="add-btn"
      aria-label={LIBRARY_COPY_VI.createPlaylistAria}
      onclick={() => (creating = true)}
    >
      <Icon name="plus" size={15} />
    </button>
  </div>
  <SidebarPlaylistList {creating} onCreateDone={() => (creating = false)} />
</nav>

<style>
  .sidebar {
    background: var(--bg-panel);
    border-right: 1px solid var(--border-hairline);
    padding: 12px 10px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-height: 0;
    overflow: hidden;
  }
  .group-title {
    margin: 0;
    padding: 6px 10px 4px;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-muted);
  }
  .group-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-top: 14px;
  }
  .add-btn {
    display: inline-flex;
    padding: 4px 6px;
    margin-right: 4px;
    border-radius: 4px;
    border: none;
    background: transparent;
    color: var(--text-secondary);
    cursor: pointer;
  }
  .add-btn:hover {
    color: var(--accent-gold);
    background: var(--bg-surface);
  }
  .nav-btn {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 7px 10px;
    border-radius: 4px;
    background: transparent;
    border: 1px solid transparent;
    color: var(--text-secondary);
    cursor: pointer;
    font-size: 13px;
    text-align: left;
  }
  .nav-label {
    flex: 1;
  }
  .nav-btn:hover {
    background: var(--bg-surface);
    color: var(--text-primary);
  }
  .nav-btn:focus-visible,
  .add-btn:focus-visible {
    outline: 2px solid var(--accent-gold);
    outline-offset: 2px;
  }
  .nav-active {
    background: var(--bg-surface);
    color: var(--accent-gold);
    border-color: rgba(224, 159, 90, 0.4);
    font-weight: 600;
  }
  .nav-count {
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }
</style>
