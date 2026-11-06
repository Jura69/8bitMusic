<script lang="ts">
  import { onMount, tick } from 'svelte'
  import AlbumDetailView from './lib/components/AlbumDetailView.svelte'
  import AlbumGrid from './lib/components/AlbumGrid.svelte'
  import ArtistDetailView from './lib/components/library-views/ArtistDetailView.svelte'
  import ArtistGrid from './lib/components/library-views/ArtistGrid.svelte'
  import AppBanners from './lib/components/AppBanners.svelte'
  import EndpointVolumeLockDialog from './lib/components/EndpointVolumeLockDialog.svelte'
  import IncompatibilityDialog from './lib/components/IncompatibilityDialog.svelte'
  import NowPlayingBar from './lib/components/NowPlayingBar.svelte'
  import NowPlayingView from './lib/components/NowPlayingView.svelte'
  import NowPlayingCoverMode from './lib/components/now-playing/NowPlayingCoverMode.svelte'
  import PlaylistEditor from './lib/components/PlaylistEditor.svelte'
  import SettingsView from './lib/components/settings/SettingsView.svelte'
  import SetupWizard from './lib/components/setup/SetupWizard.svelte'
  import AppSidebar from './lib/components/shell/AppSidebar.svelte'
  import AppTopbar from './lib/components/shell/AppTopbar.svelte'
  import VirtualTrackTable from './lib/components/VirtualTrackTable.svelte'
  import { compatStore } from './lib/stores/compat.svelte'
  import { endpointVolumeStore } from './lib/stores/endpoint-volume.svelte'
  import { libraryStore } from './lib/stores/library.svelte'
  import { playerStore } from './lib/stores/player.svelte'
  import { playlistsStore } from './lib/stores/playlists.svelte'
  import { setupWizardStore, shouldOpenOnStartup } from './lib/stores/setup-wizard.svelte'
  import { browserStorage, decideCoverModeKey, isTextEntryTarget, uiPrefsStore } from './lib/stores/ui-prefs.svelte'
  import { apiOutputSettings } from './lib/api/commands'

  let searchInputEl = $state<HTMLInputElement | null>(null)

  const coverModeActive = $derived(
    libraryStore.activeView === 'now_playing' && uiPrefsStore.nowPlayingMode === 'cover',
  )

  $effect(() => {
    if (playerStore.errorBanner) {
      void compatStore.refreshCompatState()
    }
  })

  function isInteractiveTarget(target: EventTarget | null): boolean {
    if (!(target instanceof HTMLElement)) return false
    const tag = target.tagName
    if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || target.isContentEditable) {
      return true
    }
    const role = target.getAttribute('role')
    return tag === 'BUTTON' || role === 'button' || role === 'radio' || role === 'tab'
  }

  const overlaysAllowed = $derived(!setupWizardStore.open && !setupWizardStore.decisionPending)

  function handleGlobalKeydown(e: KeyboardEvent): void {
    if (setupWizardStore.open) return
    if (e.defaultPrevented) return
    if (compatStore.activeIncompat && e.key === 'Escape') {
      e.preventDefault()
      compatStore.dismissIncompat()
      return
    }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') {
      e.preventDefault()
      libraryStore.activeView = 'tracks'
      void tick().then(() => {
        searchInputEl?.focus()
        searchInputEl?.select()
      })
      return
    }
    if (e.key === 'Escape') {
      if (libraryStore.activeView === 'album_detail') {
        e.preventDefault()
        libraryStore.closeAlbumDetail()
        return
      }
      if (libraryStore.activeView === 'artist_detail') {
        e.preventDefault()
        libraryStore.closeArtistDetail()
        return
      }
      if (libraryStore.activeView === 'now_playing') {
        e.preventDefault()
        libraryStore.closeNowPlaying()
        return
      }
    }
    const coverAction = decideCoverModeKey({
      key: e.key,
      ctrlKey: e.ctrlKey,
      altKey: e.altKey,
      metaKey: e.metaKey,
      textEntryFocused: e.target instanceof HTMLElement && isTextEntryTarget(e.target),
      dialogOpen: compatStore.activeIncompat !== null || endpointVolumeStore.consentOpen,
      activeView: libraryStore.activeView,
      mode: uiPrefsStore.nowPlayingMode,
    })
    if (coverAction !== 'none') {
      e.preventDefault()
      uiPrefsStore.setNowPlayingMode(coverAction === 'to_console' ? 'console' : 'cover')
      if (coverAction === 'open_cover') libraryStore.openNowPlaying()
      return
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
    playerStore.setDocumentHidden(document.hidden)
  }

  onMount(() => {
    void playerStore.init(
      (progress) => libraryStore.handleScanProgress(progress),
      () => void libraryStore.refreshCatalog(),
      () => void libraryStore.refreshAfterCoverBackfill(),
    )
    void compatStore.init()
    void endpointVolumeStore.init()
    void libraryStore.refreshCatalog()
    void playlistsStore.refreshPlaylists()
    void decideSetupOnStartup()
  })

  async function decideSetupOnStartup(): Promise<void> {
    try {
      const settings = await apiOutputSettings()
      if (shouldOpenOnStartup(browserStorage(), settings)) setupWizardStore.start()
    } catch {
      return
    } finally {
      setupWizardStore.decisionPending = false
    }
  }
</script>

<svelte:window onkeydown={handleGlobalKeydown} />
<svelte:document onvisibilitychange={handleVisibilityChange} />

{#if coverModeActive}
  <div class="cover-shell">
    <div class="cover-banners">
      <AppBanners showFolderPrompt={overlaysAllowed} />
    </div>
    <NowPlayingCoverMode />
  </div>
{:else}
  <div class="studio-shell">
    <AppTopbar bind:searchInputEl />

    <AppBanners showFolderPrompt={overlaysAllowed} />

    <div class="workspace-body">
      <AppSidebar />

      <main class="main-stage">
        {#if libraryStore.activeView === 'tracks'}
          <VirtualTrackTable />
        {:else if libraryStore.activeView === 'albums'}
          <AlbumGrid />
        {:else if libraryStore.activeView === 'album_detail'}
          <AlbumDetailView />
        {:else if libraryStore.activeView === 'artists'}
          <ArtistGrid />
        {:else if libraryStore.activeView === 'artist_detail'}
          <ArtistDetailView />
        {:else if libraryStore.activeView === 'playlist'}
          <PlaylistEditor />
        {:else if libraryStore.activeView === 'now_playing'}
          <NowPlayingView />
        {:else if libraryStore.activeView === 'settings'}
          <SettingsView />
        {/if}
      </main>
    </div>

    <NowPlayingBar />
  </div>
{/if}

{#if overlaysAllowed && compatStore.activeIncompat}
  <IncompatibilityDialog payload={compatStore.activeIncompat} />
{/if}
{#if overlaysAllowed && endpointVolumeStore.consentOpen}
  <EndpointVolumeLockDialog />
{/if}
{#if setupWizardStore.open}
  <SetupWizard />
{/if}

<style>
  .studio-shell { display: flex; flex-direction: column; width: 100%; height: 100vh; background: var(--bg-chassis); color: var(--text-primary); }
  .workspace-body { flex: 1; display: grid; grid-template-columns: 220px 1fr; min-height: 0; }
  .cover-shell { display: flex; flex-direction: column; width: 100%; height: 100vh; background: var(--bg-chassis); }
  .cover-banners { position: relative; z-index: 60; flex-shrink: 0; }
  .main-stage { min-width: 0; min-height: 0; height: 100%; overflow: hidden; }
  @media (max-width: 900px) {
    .workspace-body { grid-template-columns: 190px 1fr; }
  }
</style>
