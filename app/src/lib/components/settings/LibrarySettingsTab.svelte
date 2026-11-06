<script lang="ts">
  import { COMMON_COPY_VI } from '../../api/copy/common-copy-vi'
  import { LIBRARY_SETTINGS_COPY_VI as COPY } from '../../api/copy/settings-copy-vi'
  import { libraryStore } from '../../stores/library.svelte'
  import Icon from '../ui/Icon.svelte'
  import InfoTip from '../ui/InfoTip.svelte'
  import TechDetails from '../ui/TechDetails.svelte'

  let confirmRemoveId = $state<number | null>(null)

  async function removeFolder(id: number): Promise<void> {
    confirmRemoveId = null
    await libraryStore.removeFolder(id)
  }
</script>

<section class="settings-card" aria-labelledby="library-folders-title">
  <header class="card-header">
    <h2 id="library-folders-title">
      {COPY.foldersTitle}
      <InfoTip text={COPY.foldersInfo} placement="down" />
    </h2>
    <div class="folder-actions">
      <button
        type="button"
        class="btn-primary"
        disabled={libraryStore.isScanning}
        onclick={() => void libraryStore.addFolder()}
      >
        <Icon name="folder" size={14} />
        {COPY.addFolder}
      </button>
      <button
        type="button"
        class="btn-secondary"
        disabled={libraryStore.isScanning || libraryStore.folders.length === 0}
        onclick={() => void libraryStore.rescan()}
      >
        <Icon name="refresh" size={14} />
        {COPY.rescan}
      </button>
    </div>
  </header>

  {#if libraryStore.isScanning && libraryStore.scanProgress}
    <p class="scan-line" role="status">
      {COPY.scanning(libraryStore.scanProgress.processed, libraryStore.scanProgress.total)}
    </p>
  {:else if libraryStore.lastScanReport}
    <div class="scan-line" role="status">
      <p>{COPY.scanDone(libraryStore.lastScanReport.total_files_seen)}</p>
      <TechDetails
        lines={[
          COPY.scanTech(
            libraryStore.lastScanReport.tags_read_count,
            libraryStore.lastScanReport.skipped_unchanged_count,
            libraryStore.lastScanReport.quarantined_count,
          ),
        ]}
      />
    </div>
  {/if}

  <ul class="folder-list">
    {#each libraryStore.folders as folder (folder.id)}
      <li class="folder-row">
        <span class="folder-path">{folder.display_path}</span>
        {#if confirmRemoveId === folder.id}
          <span class="confirm">
            <span>{COPY.removeConfirm(folder.display_path)}</span>
            <button type="button" class="btn-danger-sm" onclick={() => void removeFolder(folder.id)}>
              {COPY.removeFolder}
            </button>
            <button type="button" class="btn-secondary" onclick={() => (confirmRemoveId = null)}>
              {COMMON_COPY_VI.cancel}
            </button>
          </span>
        {:else}
          <button type="button" class="btn-secondary" onclick={() => (confirmRemoveId = folder.id)}>
            {COPY.removeFolder}
          </button>
        {/if}
      </li>
    {:else}
      <li class="muted-note">{COPY.noFolders}</li>
    {/each}
  </ul>

  {#if libraryStore.quarantined.length > 0}
    <details class="unreadable">
      <summary>
        {COPY.unreadableTitle(libraryStore.quarantined.length)}
        <InfoTip text={COPY.unreadableInfo} />
      </summary>
      <ul>
        {#each libraryStore.quarantined as q (q.id)}
          <li><code>{q.file_name}</code></li>
        {/each}
      </ul>
    </details>
  {/if}
</section>

<style>
  .settings-card {
    background: var(--bg-surface);
    border: 1px solid var(--border-hairline);
    border-radius: 6px;
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .card-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }
  .card-header h2 {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin: 0;
    font-family: var(--font-display);
    font-size: 15px;
    color: var(--text-primary);
  }
  .folder-actions {
    display: flex;
    gap: 8px;
  }
  .scan-line,
  .scan-line p {
    margin: 0;
    font-size: 12.5px;
    color: var(--text-secondary);
  }
  .folder-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .folder-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
    padding: 8px 10px;
    border: 1px solid var(--border-hairline);
    border-radius: 4px;
    background: var(--bg-panel);
  }
  .folder-path {
    font-size: 12.5px;
    color: var(--text-primary);
    word-break: break-all;
  }
  .confirm {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    font-size: 12.5px;
    color: var(--badge-warn-fg);
  }
  .muted-note {
    font-size: 12.5px;
    color: var(--text-muted);
  }
  .unreadable summary {
    display: flex;
    align-items: center;
    gap: 4px;
    cursor: pointer;
    font-size: 12.5px;
    color: var(--text-secondary);
  }
  .unreadable ul {
    margin: 6px 0 0;
    padding-left: 18px;
    font-size: 12px;
    color: var(--text-muted);
  }
  .btn-primary,
  .btn-secondary,
  .btn-danger-sm {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border-radius: 4px;
    padding: 6px 12px;
    font-size: 12.5px;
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
  .btn-danger-sm {
    background: var(--badge-err-bg);
    color: var(--badge-err-fg);
    border: 1px solid var(--badge-err-fg);
  }
  .btn-primary:disabled,
  .btn-secondary:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
</style>
