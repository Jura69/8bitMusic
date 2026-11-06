<script lang="ts">
  import { LIBRARY_COPY_VI } from '../../api/copy/library-copy-vi'
  import type { IconName } from '../../api/icon-paths'
  import { libraryStore } from '../../stores/library.svelte'
  import Icon from '../ui/Icon.svelte'

  interface Props {
    message: string
    icon?: IconName
    onClearFilter?: () => void
  }

  let { message, icon = 'music', onClearFilter }: Props = $props()
</script>

<div class="empty-state">
  <span class="empty-icon"><Icon name={icon} size={32} /></span>
  <p>{message}</p>
  {#if onClearFilter}
    <button type="button" class="empty-secondary" onclick={onClearFilter}>{LIBRARY_COPY_VI.clearFilter}</button>
  {:else}
    <button
      type="button"
      class="empty-primary"
      disabled={libraryStore.isScanning}
      onclick={() => void libraryStore.addFolder()}
    >
      <Icon name="folder" size={14} />
      {LIBRARY_COPY_VI.addFolder}
    </button>
  {/if}
</div>

<style>
  .empty-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    padding: 48px 20px;
    text-align: center;
    color: var(--text-secondary);
  }
  .empty-icon {
    color: var(--text-muted);
  }
  .empty-state p {
    margin: 0;
    font-size: 14px;
  }
  .empty-primary,
  .empty-secondary {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 7px 14px;
    border-radius: 4px;
    font-size: 13px;
    cursor: pointer;
  }
  .empty-primary {
    background: var(--accent-gold);
    color: #0b0d11;
    border: 1px solid var(--accent-gold);
    font-weight: 600;
  }
  .empty-secondary {
    background: var(--bg-elevated);
    color: var(--text-primary);
    border: 1px solid var(--border-hairline);
  }
</style>
