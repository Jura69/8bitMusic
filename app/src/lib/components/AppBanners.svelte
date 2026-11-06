<script lang="ts">
  import { compatStore } from '../stores/compat.svelte'
  import { endpointVolumeStore } from '../stores/endpoint-volume.svelte'
  import { libraryStore } from '../stores/library.svelte'
  import { playerStore } from '../stores/player.svelte'
  import { playlistsStore } from '../stores/playlists.svelte'
  import AddFolderPrompt from './AddFolderPrompt.svelte'

  const activeError = $derived(
    playerStore.errorBanner ?? libraryStore.errorBanner ?? playlistsStore.errorBanner,
  )

  function dismissAllErrors(): void {
    playerStore.clearError()
    libraryStore.errorBanner = null
    playlistsStore.errorBanner = null
  }
</script>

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

{#if endpointVolumeStore.revertNotice}
  <div class="reconnect-banner" role="status">
    <span>🔒 {endpointVolumeStore.revertNotice}</span>
    <button type="button" class="error-close" onclick={() => endpointVolumeStore.clearRevertNotice()}>
      Đã hiểu ✕
    </button>
  </div>
{/if}

{#if activeError}
  <div class="error-banner" role="alert">
    <span>⚠ {activeError}</span>
    <button type="button" class="error-close" onclick={dismissAllErrors}>Đã hiểu ✕</button>
  </div>
{/if}

<style>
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
</style>
