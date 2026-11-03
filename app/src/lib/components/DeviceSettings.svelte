<script lang="ts">
  import type { BackendChoice, DsdModeChoice, OutputDeviceDto } from '../api/types'
  import { libraryStore } from '../stores/library.svelte'
  import { playerStore } from '../stores/player.svelte'

  let pendingDopDevice = $state<OutputDeviceDto | null>(null)

  const selectedDeviceInfo = $derived(
    playerStore.devices.find((d) => d.id === playerStore.deviceId) ??
      playerStore.devices.find((d) => d.is_default) ??
      null,
  )

  async function handleBackendChange(nextBackend: BackendChoice): Promise<void> {
    await playerStore.loadDevices(nextBackend)
    const defDev =
      playerStore.devices.find((d) => d.is_default) ?? playerStore.devices[0] ?? null
    await playerStore.selectOutput(nextBackend, defDev ? defDev.id : null, playerStore.dsdMode)
  }

  async function handleDeviceSelect(e: Event): Promise<void> {
    const target = e.currentTarget as HTMLSelectElement
    const devId = target.value || null
    await playerStore.selectOutput(playerStore.backend, devId, playerStore.dsdMode)
  }

  async function handleDsdModeChange(mode: DsdModeChoice): Promise<void> {
    await playerStore.selectOutput(playerStore.backend, playerStore.deviceId, mode)
  }

  function requestDopToggle(dev: OutputDeviceDto): void {
    if (dev.dop_enabled) {
      void playerStore.setDopEnabled(dev.id, false)
    } else {
      pendingDopDevice = dev
    }
  }

  async function confirmDopDialog(dacReportedDsd: boolean): Promise<void> {
    const dev = pendingDopDevice
    pendingDopDevice = null
    if (!dev) return
    await playerStore.setDopEnabled(dev.id, dacReportedDsd)
  }
</script>

<section class="settings-view" aria-label="Cài đặt Thư viện và Thiết bị Đầu ra">
  <div class="settings-card">
    <header class="card-header">
      <h2>1. ĐẦU RA ÂM THANH ĐỘC QUYỀN (EXCLUSIVE OUTPUT)</h2>
      <p>Chỉ sử dụng WASAPI Exclusive hoặc ASIO. Tuyệt đối không qua bộ trộn hệ điều hành.</p>
    </header>

    <div class="field-row">
      <span class="field-label">Giao thức Backend:</span>
      <div class="segmented">
        <button
          type="button"
          class="seg-btn"
          class:seg-active={playerStore.backend === 'wasapi_exclusive'}
          onclick={() => void handleBackendChange('wasapi_exclusive')}
        >
          WASAPI Exclusive
        </button>
        <button
          type="button"
          class="seg-btn"
          class:seg-active={playerStore.backend === 'asio'}
          onclick={() => void handleBackendChange('asio')}
        >
          ASIO
        </button>
      </div>
    </div>

    <div class="field-row">
      <label class="field-label" for="output-device-select">Thiết bị DAC / Driver:</label>
      <div class="device-select-group">
        <select
          id="output-device-select"
          class="select-box"
          value={playerStore.deviceId ?? ''}
          onchange={handleDeviceSelect}
        >
          <option value="">-- Thiết bị mặc định --</option>
          {#each playerStore.devices as dev (dev.id)}
            <option value={dev.id}>
              {dev.name} {dev.is_default ? '(Mặc định)' : ''}
            </option>
          {/each}
        </select>
        <button
          type="button"
          class="btn-secondary"
          onclick={() => void playerStore.loadDevices(playerStore.backend)}
        >
          ↻ Làm mới
        </button>
      </div>
    </div>

    {#if selectedDeviceInfo?.dll_path}
      <div class="dll-info">
        <span>ASIO InprocServer32 DLL:</span>
        <code>{selectedDeviceInfo.dll_path}</code>
      </div>
    {/if}

    {#if playerStore.backend === 'asio'}
      <div class="field-row">
        <span class="field-label">Chế độ truyền DSD (ASIO):</span>
        <div class="segmented">
          <button
            type="button"
            class="seg-btn"
            class:seg-active={playerStore.dsdMode === 'native'}
            onclick={() => void handleDsdModeChange('native')}
          >
            Native DSD (ASIO IoFormat)
          </button>
          <button
            type="button"
            class="seg-btn"
            class:seg-active={playerStore.dsdMode === 'dop'}
            onclick={() => void handleDsdModeChange('dop')}
          >
            DoP (DSD over PCM)
          </button>
        </div>
      </div>
    {/if}

    {#if selectedDeviceInfo}
      <div class="field-row">
        <span class="field-label">Cho phép đóng gói DoP trên thiết bị này:</span>
        <div class="dop-row">
          <button
            type="button"
            class="btn-secondary"
            onclick={() => requestDopToggle(selectedDeviceInfo)}
          >
            {selectedDeviceInfo.dop_enabled ? 'Đang BẬT DoP (Nhấn để tắt)' : 'Đang TẮT DoP (Nhấn để bật)'}
          </button>
          {#if selectedDeviceInfo.is_known_dop}
            <span class="known-dop-tag">Đã xác thực phần cứng (SHANLING ONIX Alpha XI1)</span>
          {/if}
        </div>
      </div>
    {/if}
  </div>

  {#if pendingDopDevice}
    <div class="dop-modal-backdrop" role="dialog" aria-modal="true" aria-label="Xác nhận DoP">
      <div class="dop-modal">
        <h3>DAC của bạn có báo DSD không?</h3>
        <p>
          Khung DoP chứa từ mã <code>0x05 / 0xFA</code> ở byte cao nhất. Chỉ bật DoP cho
          <strong>{pendingDopDevice.name}</strong> nếu DAC hỗ trợ giải mã DoP thật sự; nếu không
          sẽ gây tiếng ồn tần số cao.
        </p>
        <div class="dop-modal-actions">
          <button
            type="button"
            class="btn-primary"
            onclick={() => void confirmDopDialog(true)}
          >
            Có, DAC báo DSD (Bật DoP)
          </button>
          <button
            type="button"
            class="btn-secondary"
            onclick={() => void confirmDopDialog(false)}
          >
            Không — Tắt DoP ngay
          </button>
        </div>
      </div>
    </div>
  {/if}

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
</section>

<style>
  .settings-view {
    padding: 18px 22px;
    overflow-y: auto;
    height: 100%;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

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

  .field-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    flex-wrap: wrap;
  }

  .field-label {
    font-size: 13px;
    color: var(--text-primary);
    font-weight: 500;
  }

  .segmented {
    display: inline-flex;
    border: 1px solid var(--border-hairline);
    border-radius: 4px;
    overflow: hidden;
  }

  .seg-btn {
    background: var(--bg-elevated);
    color: var(--text-secondary);
    border: none;
    padding: 6px 14px;
    font-size: 12.5px;
    cursor: pointer;
  }

  .seg-active {
    background: var(--accent-gold);
    color: #0b0d11;
    font-weight: 600;
  }

  .device-select-group {
    display: flex;
    gap: 8px;
    align-items: center;
  }

  .select-box {
    background: var(--bg-elevated);
    color: var(--text-primary);
    border: 1px solid var(--border-hairline);
    border-radius: 4px;
    padding: 6px 10px;
    font-size: 13px;
    min-width: 280px;
  }

  .dll-info {
    background: var(--bg-panel);
    padding: 8px 12px;
    border-radius: 4px;
    border: 1px solid var(--border-hairline);
    font-size: 12px;
    color: var(--text-secondary);
    display: flex;
    gap: 8px;
    align-items: center;
  }

  .dll-info code {
    font-family: var(--font-mono);
    color: var(--text-primary);
  }

  .dop-row {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .known-dop-tag {
    font-family: var(--font-mono);
    font-size: 11.5px;
    color: var(--badge-bp-fg);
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

  .dop-modal-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.72);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 100;
  }

  .dop-modal {
    background: var(--bg-surface);
    border: 1px solid var(--accent-gold);
    border-radius: 6px;
    padding: 18px 20px;
    max-width: 440px;
    color: var(--text-primary);
  }

  .dop-modal h3 {
    margin: 0 0 8px;
    color: var(--badge-warn-fg);
  }

  .dop-modal p {
    font-size: 13px;
    color: var(--text-secondary);
    margin: 0 0 14px;
  }

  .dop-modal-actions {
    display: flex;
    gap: 8px;
    justify-content: flex-end;
  }

  .muted-note {
    color: var(--text-muted);
    font-size: 12.5px;
    margin: 0;
  }
</style>
