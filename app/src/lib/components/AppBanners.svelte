<script lang="ts">
  import { ENDPOINT_VOLUME_COPY_VI } from '../api/copy/endpoint-volume-copy-vi'
  import { PLAYER_COPY_VI } from '../api/copy/player-copy-vi'
  import { splitErrorDetail } from '../api/error-detail-split'
  import { compatStore } from '../stores/compat.svelte'
  import { endpointVolumeStore } from '../stores/endpoint-volume.svelte'
  import { libraryStore } from '../stores/library.svelte'
  import { playerStore } from '../stores/player.svelte'
  import { playlistsStore } from '../stores/playlists.svelte'
  import AddFolderPrompt from './AddFolderPrompt.svelte'
  import Icon from './ui/Icon.svelte'
  import InfoTip from './ui/InfoTip.svelte'
  import TechDetails from './ui/TechDetails.svelte'

  interface Props {
    showFolderPrompt?: boolean
  }

  let { showFolderPrompt = true }: Props = $props()

  const activeError = $derived(
    playerStore.errorBanner ?? libraryStore.errorBanner ?? playlistsStore.errorBanner,
  )
  const errorParts = $derived(splitErrorDetail(activeError))

  function dismissAllErrors(): void {
    playerStore.clearError()
    libraryStore.errorBanner = null
    playlistsStore.errorBanner = null
  }
</script>

{#if compatStore.reconnectPrompt}
  <div class="banner info-banner" role="status">
    <span class="banner-text">
      <Icon name="plug" />
      {PLAYER_COPY_VI.reconnected(compatStore.reconnectPrompt.device_name)}
    </span>
    <div class="banner-actions">
      <button type="button" class="banner-primary" onclick={() => void compatStore.acceptReconnectPrompt()}>
        {compatStore.reconnectPrompt.label_vi}
      </button>
      <button
        type="button"
        class="banner-close"
        aria-label={PLAYER_COPY_VI.closeAria}
        onclick={() => compatStore.dismissReconnectPrompt()}
      >
        <Icon name="close" size={14} />
      </button>
    </div>
  </div>
{/if}

{#if showFolderPrompt}
  <AddFolderPrompt />
{/if}

{#if endpointVolumeStore.revertNotice}
  <div class="banner info-banner" role="status">
    <span class="banner-text">
      <Icon name="lock" />
      {ENDPOINT_VOLUME_COPY_VI.revertNotice}
      <InfoTip text={endpointVolumeStore.revertNotice} placement="down" />
    </span>
    <button
      type="button"
      class="banner-close"
      aria-label={PLAYER_COPY_VI.closeAria}
      onclick={() => endpointVolumeStore.clearRevertNotice()}
    >
      <Icon name="close" size={14} />
    </button>
  </div>
{/if}

{#if activeError}
  <div class="banner error-banner" role="alert">
    <div class="banner-body">
      {#each errorParts.messages as message, idx (idx)}
        <span class="banner-text">
          {#if idx === 0}<Icon name="warning" />{/if}
          {message}
        </span>
      {/each}
      {#if errorParts.details.length > 0}
        <TechDetails lines={errorParts.details} />
      {/if}
    </div>
    <button type="button" class="banner-close" aria-label={PLAYER_COPY_VI.closeAria} onclick={dismissAllErrors}>
      <Icon name="close" size={14} />
    </button>
  </div>
{/if}

<style>
  .banner {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 12px;
    padding: 8px 18px;
    border-bottom: 1px solid var(--border-hairline);
    font-size: 12.5px;
  }
  .info-banner { background: var(--bg-surface); color: var(--accent-gold); }
  .error-banner {
    background: var(--badge-err-bg);
    color: var(--badge-err-fg);
    border-bottom-color: rgba(248, 113, 113, 0.45);
  }
  .banner-body { display: flex; flex-direction: column; gap: 4px; min-width: 0; }
  .banner-text { display: inline-flex; align-items: center; gap: 6px; }
  .banner-actions { display: flex; gap: 8px; align-items: center; }
  .banner-primary {
    background: var(--accent-gold); color: #0b0d11; border: none; border-radius: 3px;
    padding: 3px 10px; font-weight: 700; cursor: pointer; font-size: 12px;
  }
  .banner-close {
    display: inline-flex; align-items: center; justify-content: center;
    background: transparent; color: inherit; border: 1px solid currentColor;
    border-radius: 3px; padding: 2px 5px; cursor: pointer; opacity: 0.8;
  }
  .banner-close:hover { opacity: 1; }
</style>
