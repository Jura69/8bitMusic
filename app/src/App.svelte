<script lang="ts">
  import { onMount } from 'svelte'
  import type { ActiveView } from './lib/api/types'
  import AddFolderPrompt from './lib/components/AddFolderPrompt.svelte'
  import AlbumDetailView from './lib/components/AlbumDetailView.svelte'
  import AlbumGrid from './lib/components/AlbumGrid.svelte'
  import DeviceSettings from './lib/components/DeviceSettings.svelte'
  import IncompatibilityDialog from './lib/components/IncompatibilityDialog.svelte'
  import NowPlayingBar from './lib/components/NowPlayingBar.svelte'
  import NowPlayingView from './lib/components/NowPlayingView.svelte'
  import PlaylistEditor from './lib/components/PlaylistEditor.svelte'
  import SearchBox from './lib/components/SearchBox.svelte'
  import VirtualTrackTable from './lib/components/VirtualTrackTable.svelte'
  import { compatStore, formatTopbarBackendLabel } from './lib/stores/compat.svelte'
  import { libraryStore } from './lib/stores/library.svelte'
  import { playerStore } from './lib/stores/player.svelte'
  import { playlistsStore } from './lib/stores/playlists.svelte'

  let searchInputEl = $state<HTMLInputElement | null>(null)

  const navItems: { id: ActiveView; label: string; badge?: () => number }[] = [
    { id: 'tracks', label: 'Bài hát', badge: () => libraryStore.totalTracks },
    { id: 'albums', label: 'Album', badge: () => libraryStore.albums.length },
    { id: 'artists', label: 'Nghệ sĩ', badge: () => libraryStore.artists.length },
    { id: 'playlists', label: 'Playlist', badge: () => playlistsStore.playlists.length },
    { id: 'now_playing', label: 'Đang phát' },
    { id: 'settings', label: 'Cài đặt & DAC' },
  ]

  const activeError = $derived(
    playerStore.errorBanner ?? libraryStore.errorBanner ?? playlistsStore.errorBanner,
  )

  $effect(() => {
    if (playerStore.errorBanner) {
      void compatStore.refreshCompatState()
    }
  })

  function dismissAllErrors(): void {
    playerStore.clearError()
    libraryStore.errorBanner = null
    playlistsStore.errorBanner = null
  }

  function isInteractiveTarget(target: EventTarget | null): boolean {
    if (!(target instanceof HTMLElement)) return false
    const tag = target.tagName
    if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || target.isContentEditable) {
      return true
    }
    return tag === 'BUTTON' || target.getAttribute('role') === 'button'
  }

  function handleGlobalKeydown(e: KeyboardEvent): void {
    if (e.defaultPrevented) return
    if (compatStore.activeIncompat && e.key === 'Escape') {
      e.preventDefault()
      compatStore.dismissIncompat()
      return
    }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') {
      e.preventDefault()
      libraryStore.activeView = 'tracks'
      searchInputEl?.focus()
      searchInputEl?.select()
      return
    }
    if (e.key === 'Escape') {
      if (libraryStore.activeView === 'album_detail') {
        e.preventDefault()
        libraryStore.closeAlbumDetail()
        return
      }
      if (libraryStore.activeView === 'now_playing') {
        e.preventDefault()
        libraryStore.closeNowPlaying()
        return
      }
    }
    if (isInteractiveTarget(e.target)) return

    if (e.code === 'Space') {
      e.preventDefault()
      void playerStore.togglePlayPause()
    } else if (e.key === 'ArrowLeft') {
      e.preventDefault()
      void playerStore.seekRelative(-5000)
    } else if (e.key === 'ArrowRight') {
      e.preventDefault()
      void playerStore.seekRelative(5000)
    }
  }

  function handleVisibilityChange(): void {
    playerStore.isHidden = document.hidden
  }

  function isNavActive(id: ActiveView): boolean {
    if (id === 'albums' && libraryStore.activeView === 'album_detail') return true
    return libraryStore.activeView === id
  }

  onMount(() => {
    void playerStore.init(
      (progress) => libraryStore.handleScanProgress(progress),
      () => void libraryStore.refreshCatalog(),
      () => void libraryStore.refreshAfterCoverBackfill(),
    )
    void compatStore.init()
    void libraryStore.refreshCatalog()
    void playlistsStore.refreshPlaylists()
  })
</script>

<svelte:window onkeydown={handleGlobalKeydown} />
<svelte:document onvisibilitychange={handleVisibilityChange} />

<div class="studio-shell">
  <header class="topbar">
    <div class="brand">
      <span class="brand-mark">8bitMusic</span>
      <span class="brand-sub">BIT-PERFECT STUDIO CONSOLE</span>
    </div>

    <SearchBox bind:inputEl={searchInputEl} />

    <div class="topbar-status">
      <span
        class="backend-pill"
        class:backend-pill-shared={compatStore.effectiveBackend === 'wasapi_shared'}
      >
        {formatTopbarBackendLabel(playerStore.backend, compatStore.effectiveBackend)}
      </span>
    </div>
  </header>

  {#if compatStore.reconnectPrompt}
    <div class="reconnect-banner" role="status">
      <span>🔌 Đã kết nối lại thiết bị: {compatStore.reconnectPrompt.device_name}</span>
      <div class="reconnect-actions">
        <button
          type="button"
          class="reconnect-btn"
          onclick={() => void compatStore.acceptReconnectPrompt()}
        >
          [{compatStore.reconnectPrompt.label_vi}]
        </button>
        <button
          type="button"
          class="error-close"
          onclick={() => compatStore.dismissReconnectPrompt()}
        >
          Đóng ✕
        </button>
      </div>
    </div>
  {/if}

  <AddFolderPrompt />

  {#if activeError}
    <div class="error-banner" role="alert">
      <span>⚠ {activeError}</span>
      <button type="button" class="error-close" onclick={dismissAllErrors}>Đã hiểu ✕</button>
    </div>
  {/if}

  <div class="workspace-body">
    <nav class="sidebar" aria-label="Điều hướng chính">
      {#each navItems as item (item.id)}
        <button
          type="button"
          class="nav-btn"
          class:nav-active={isNavActive(item.id)}
          onclick={() => (libraryStore.activeView = item.id)}
        >
          <span>{item.label}</span>
          {#if item.badge}
            <span class="nav-count">{item.badge()}</span>
          {/if}
        </button>
      {/each}
    </nav>

    <main class="main-stage">
      {#if libraryStore.activeView === 'tracks'}
        <VirtualTrackTable />
      {:else if libraryStore.activeView === 'albums'}
        <AlbumGrid mode="albums" />
      {:else if libraryStore.activeView === 'album_detail'}
        <AlbumDetailView />
      {:else if libraryStore.activeView === 'artists'}
        <AlbumGrid mode="artists" />
      {:else if libraryStore.activeView === 'playlists'}
        <PlaylistEditor />
      {:else if libraryStore.activeView === 'now_playing'}
        <NowPlayingView />
      {:else if libraryStore.activeView === 'settings'}
        <DeviceSettings />
      {/if}
    </main>
  </div>

  <NowPlayingBar />

  {#if compatStore.activeIncompat}
    <IncompatibilityDialog payload={compatStore.activeIncompat} />
  {/if}
</div>

<style>
  .studio-shell { display: flex; flex-direction: column; width: 100%; height: 100vh; background: var(--bg-chassis); color: var(--text-primary); }
  .topbar {
    display: flex; align-items: center; justify-content: space-between; gap: 16px;
    padding: 8px 18px; background: var(--bg-panel); border-bottom: 1px solid var(--border-hairline); height: 50px;
  }
  .brand { display: flex; align-items: baseline; gap: 10px; }
  .brand-mark { font-family: var(--font-display); font-size: 17px; font-weight: 700; color: var(--text-primary); letter-spacing: 0.03em; }
  .brand-sub { font-family: var(--font-mono); font-size: 10.5px; color: var(--accent-gold); letter-spacing: 0.08em; }
  .backend-pill {
    font-family: var(--font-mono); font-size: 11px; color: var(--text-secondary);
    background: var(--bg-surface); border: 1px solid var(--border-hairline); padding: 3px 9px; border-radius: 3px;
  }
  .backend-pill-shared { color: var(--badge-warn-fg); background: var(--badge-warn-bg); border-color: rgba(251, 191, 36, 0.45); }
  .reconnect-banner {
    display: flex; justify-content: space-between; align-items: center; padding: 8px 18px;
    background: var(--bg-surface); color: var(--accent-gold); border-bottom: 1px solid var(--border-hairline); font-size: 12.5px;
  }
  .reconnect-actions { display: flex; gap: 8px; align-items: center; }
  .reconnect-btn { background: var(--accent-gold); color: #0b0d11; border: none; border-radius: 3px; padding: 3px 10px; font-weight: 700; cursor: pointer; font-size: 12px; }
  .error-banner {
    display: flex; justify-content: space-between; align-items: center; padding: 8px 18px;
    background: var(--badge-err-bg); color: var(--badge-err-fg);
    border-bottom: 1px solid rgba(248, 113, 113, 0.45); font-size: 12.5px;
  }
  .error-close {
    background: transparent; color: var(--badge-err-fg); border: 1px solid rgba(248, 113, 113, 0.5);
    border-radius: 3px; padding: 2px 8px; cursor: pointer; font-size: 11.5px;
  }
  .workspace-body { flex: 1; display: grid; grid-template-columns: 200px 1fr; min-height: 0; }
  .sidebar { background: var(--bg-panel); border-right: 1px solid var(--border-hairline); padding: 12px 10px; display: flex; flex-direction: column; gap: 4px; }
  .nav-btn {
    display: flex; justify-content: space-between; align-items: center; padding: 8px 12px;
    border-radius: 4px; background: transparent; border: 1px solid transparent;
    color: var(--text-secondary); cursor: pointer; font-size: 13px; text-align: left;
  }
  .nav-btn:hover { background: var(--bg-surface); color: var(--text-primary); }
  .nav-btn:focus-visible { outline: 2px solid var(--accent-gold); outline-offset: 2px; }
  .nav-active { background: var(--bg-surface); color: var(--accent-gold); border-color: rgba(224, 159, 90, 0.4); font-weight: 600; }
  .nav-count { font-family: var(--font-mono); font-size: 11px; color: var(--text-muted); font-variant-numeric: tabular-nums; }
  .main-stage { min-width: 0; min-height: 0; height: 100%; overflow: hidden; }
</style>
