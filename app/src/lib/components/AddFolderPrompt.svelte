<script lang="ts">
  import { LIBRARY_COPY_VI } from '../api/copy/library-copy-vi'
  import { libraryStore } from '../stores/library.svelte'
  import { playerStore } from '../stores/player.svelte'
  import Icon from './ui/Icon.svelte'

  let busyToken = $state<number | null>(null)

  async function handleConfirm(token: number): Promise<void> {
    busyToken = token
    try {
      await playerStore.confirmDroppedFolder(token, () => {
        void libraryStore.refreshCatalog()
      })
    } finally {
      busyToken = null
    }
  }

  function handleDismiss(token: number): void {
    playerStore.dismissDroppedFolder(token)
  }
</script>

{#if playerStore.folderPrompts.length > 0}
  <div class="folder-prompt-stack" role="region" aria-label={LIBRARY_COPY_VI.addFolderPromptAria}>
    {#each playerStore.folderPrompts as prompt (prompt.token)}
      <div class="folder-prompt-banner">
        <span class="folder-prompt-text">
          <Icon name="folder" />
          {LIBRARY_COPY_VI.addFolderPrompt(prompt.display_name)}
        </span>
        <div class="folder-prompt-actions">
          <button
            type="button"
            class="folder-confirm-btn"
            disabled={busyToken === prompt.token}
            onclick={() => void handleConfirm(prompt.token)}
          >
            {busyToken === prompt.token ? LIBRARY_COPY_VI.addFolderScanning : LIBRARY_COPY_VI.addFolderConfirm}
          </button>
          <button
            type="button"
            class="folder-dismiss-btn"
            disabled={busyToken === prompt.token}
            onclick={() => handleDismiss(prompt.token)}
          >
            {LIBRARY_COPY_VI.addFolderSkip}
          </button>
        </div>
      </div>
    {/each}
  </div>
{/if}

<style>
  .folder-prompt-stack {
    display: flex;
    flex-direction: column;
  }
  .folder-prompt-banner {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    padding: 8px 18px;
    background: var(--bg-surface);
    color: var(--text-primary);
    border-bottom: 1px solid var(--border-hairline);
    font-size: 12.5px;
  }
  .folder-prompt-text {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .folder-prompt-actions {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .folder-confirm-btn {
    background: var(--accent-gold);
    color: #0b0d11;
    border: none;
    border-radius: 3px;
    padding: 3px 10px;
    font-weight: 700;
    cursor: pointer;
    font-size: 12px;
  }
  .folder-confirm-btn:disabled {
    opacity: 0.6;
    cursor: wait;
  }
  .folder-dismiss-btn {
    background: transparent;
    color: var(--text-secondary);
    border: 1px solid var(--border-hairline);
    border-radius: 3px;
    padding: 2px 8px;
    cursor: pointer;
    font-size: 11.5px;
  }
</style>
