<script lang="ts">
  import { libraryStore } from '../../stores/library.svelte'
</script>

<div class="settings-card">
  <header class="card-header">
    <h2>2. THƯ MỤC NHẠC & BỘ QUÉT STREAM-MEASURED</h2>
    <p>Đường dẫn được chọn trực tiếp từ hộp thoại hệ điều hành phía Rust (bảo mật tuyệt đối).</p>
  </header>

  <div class="folder-actions">
    <button
      type="button"
      class="btn-primary"
      disabled={libraryStore.isScanning}
      onclick={() => void libraryStore.addFolder()}
    >
      + Thêm thư mục nhạc...
    </button>
    <button
      type="button"
      class="btn-secondary"
      disabled={libraryStore.isScanning || libraryStore.folders.length === 0}
      onclick={() => void libraryStore.rescan()}
    >
      ↻ Quét lại toàn bộ
    </button>
  </div>

  {#if libraryStore.isScanning || libraryStore.scanProgress}
    <div class="scan-progress-box" role="status">
      <span>
        Đang quét thư viện...
        {#if libraryStore.scanProgress}
          ({libraryStore.scanProgress.processed} / {libraryStore.scanProgress.total} tệp)
        {/if}
      </span>
    </div>
  {/if}

  {#if libraryStore.lastScanReport}
    <div class="scan-summary">
      Đã quét {libraryStore.lastScanReport.total_files_seen} tệp • Đọc mới
      {libraryStore.lastScanReport.tags_read_count} • Bỏ qua (không đổi)
      {libraryStore.lastScanReport.skipped_unchanged_count} • Cách ly
      {libraryStore.lastScanReport.quarantined_count}
    </div>
  {/if}

  <div class="folder-list">
    {#each libraryStore.folders as folder (folder.id)}
      <div class="folder-row">
        <code>{folder.display_path}</code>
        <button
          type="button"
          class="btn-danger-sm"
          onclick={() => void libraryStore.removeFolder(folder.id)}
        >
          Gỡ bỏ
        </button>
      </div>
    {:else}
      <p class="muted-note">Chưa có thư mục nhạc nào được cấu hình.</p>
    {/each}
  </div>

  {#if libraryStore.quarantined.length > 0}
    <div class="quarantine-box">
      <h3>Tệp bị cách ly (Quarantined — {libraryStore.quarantined.length})</h3>
      <ul>
        {#each libraryStore.quarantined as q (q.id)}
          <li><code>{q.file_name}</code> ({q.size} bytes)</li>
        {/each}
      </ul>
    </div>
  {/if}
</div>

<style>
  .settings-card {
    background: var(--bg-surface);
    border: 1px solid var(--border-hairline);
    border-radius: 6px;
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .card-header h2 {
    margin: 0 0 4px;
    font-family: var(--font-display);
    font-size: 14px;
    letter-spacing: 0.05em;
    color: var(--accent-gold);
  }

  .card-header p {
    margin: 0;
    font-size: 12.5px;
    color: var(--text-secondary);
  }

  .folder-actions {
    display: flex;
    gap: 10px;
  }

  .btn-primary {
    background: var(--accent-gold);
    color: #0b0d11;
    border: 1px solid var(--accent-gold);
    border-radius: 4px;
    padding: 6px 14px;
    font-weight: 600;
    font-size: 12.5px;
    cursor: pointer;
  }

  .btn-secondary {
    background: var(--bg-elevated);
    color: var(--text-primary);
    border: 1px solid var(--border-hairline);
    border-radius: 4px;
    padding: 6px 12px;
    font-size: 12.5px;
    cursor: pointer;
  }

  .btn-danger-sm {
    background: var(--badge-err-bg);
    color: var(--badge-err-fg);
    border: 1px solid rgba(248, 113, 113, 0.4);
    border-radius: 3px;
    padding: 3px 8px;
    font-size: 11.5px;
    cursor: pointer;
  }

  .folder-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .folder-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    background: var(--bg-panel);
    padding: 8px 12px;
    border-radius: 4px;
    border: 1px solid var(--border-hairline);
  }

  .scan-progress-box,
  .scan-summary {
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--accent-gold);
    padding: 6px 10px;
    background: var(--bg-panel);
    border-radius: 4px;
  }

  .quarantine-box {
    border-top: 1px solid var(--border-hairline);
    padding-top: 10px;
    color: var(--badge-warn-fg);
    font-size: 12.5px;
  }

  .muted-note {
    color: var(--text-muted);
    font-size: 12.5px;
    margin: 0;
  }
</style>
