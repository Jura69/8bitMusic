<script lang="ts">
  import { SETUP_COPY_VI as COPY } from '../../api/copy/setup-copy-vi'
  import { libraryStore } from '../../stores/library.svelte'
  import { setupWizardStore, shouldOfferAddFolder } from '../../stores/setup-wizard.svelte'
  import Icon from '../ui/Icon.svelte'

  const offerFolder = $derived(shouldOfferAddFolder(libraryStore.catalogLoaded, libraryStore.folders.length))

  async function addFolder(): Promise<void> {
    setupWizardStore.finish()
    await libraryStore.addFolder()
  }
</script>

<h2 id="setup-step-title" class="step-title">{COPY.doneTitle}</h2>
{#if offerFolder}
  <p class="step-note">{COPY.doneAddFolder}</p>
  <div class="done-actions">
    <button type="button" class="btn-primary" onclick={() => void addFolder()}>
      <Icon name="folder" size={14} />
      {COPY.doneAddFolderButton}
    </button>
    <button type="button" class="btn-secondary" onclick={() => setupWizardStore.finish()}>{COPY.doneLater}</button>
  </div>
{:else}
  <div class="done-actions">
    <button type="button" class="btn-primary" onclick={() => setupWizardStore.finish()}>{COPY.doneStart}</button>
  </div>
{/if}

<style>
  .step-title {
    margin: 0;
    font-family: var(--font-display);
    font-size: 18px;
    color: var(--text-primary);
  }
  .step-note {
    margin: 0;
    font-size: 13px;
    color: var(--text-secondary);
  }
  .done-actions {
    display: flex;
    gap: 8px;
    margin-top: 8px;
  }
  .btn-primary,
  .btn-secondary {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border-radius: 4px;
    padding: 7px 14px;
    font-size: 13px;
    cursor: pointer;
  }
  .btn-primary {
    background: var(--accent-gold);
    color: #0b0d11;
    border: 1px solid var(--accent-gold);
    font-weight: 600;
  }
  .btn-secondary {
    background: var(--bg-elevated);
    color: var(--text-primary);
    border: 1px solid var(--border-hairline);
  }
</style>
