<script lang="ts">
  import type { BackendChoice, DsdModeChoice, OutputDeviceDto } from '../../api/types'
  import { compatStore } from '../../stores/compat.svelte'
  import { playerStore } from '../../stores/player.svelte'
  import DopConfirmModal from './DopConfirmModal.svelte'

  let pendingDopDevice = $state<OutputDeviceDto | null>(null)

  const selectedDeviceInfo = $derived(
    playerStore.devices.find(
      (d) => d.id === (playerStore.deviceId ?? compatStore.effectiveDeviceId),
    ) ??
      playerStore.devices.find((d) => d.is_default) ??
      null,
  )
  const isSelectedDeviceShared = $derived(
    Boolean(selectedDeviceInfo && compatStore.isSharedForDevice(selectedDeviceInfo.id)),
  )

  async function handleBackendChange(nextBackend: BackendChoice): Promise<void> {
    await playerStore.loadDevices(nextBackend)
    const defDev =
      playerStore.devices.find((d) => d.is_default) ?? playerStore.devices[0] ?? null
    await playerStore.selectOutput(nextBackend, defDev ? defDev.id : null, playerStore.dsdMode)
    await compatStore.refreshCompatState()
  }

  async function handleDeviceSelect(e: Event): Promise<void> {
    const target = e.currentTarget as HTMLSelectElement
    const devId = target.value || null
    await playerStore.selectOutput(playerStore.backend, devId, playerStore.dsdMode)
    await compatStore.refreshCompatState()
  }

  async function handleDsdModeChange(mode: DsdModeChoice): Promise<void> {
    await playerStore.selectOutput(playerStore.backend, playerStore.deviceId, mode)
    await compatStore.refreshCompatState()
  }

  async function toggleSharedForSelectedDevice(): Promise<void> {
    if (!selectedDeviceInfo) return
    await compatStore.setSharedForDevice(selectedDeviceInfo.id, !isSelectedDeviceShared)
  }

  function requestDopToggle(dev: OutputDeviceDto): void {
    if (dev.is_wrapper) return
    if (dev.dop_enabled) {
      void playerStore.setDopEnabled(dev.id, false)
    } else {
      pendingDopDevice = dev
    }
  }

  async function confirmDopDialog(dacReportedDsd: boolean): Promise<void> {
    const dev = pendingDopDevice
    pendingDopDevice = null
    if (!dev || dev.is_wrapper) return
    await playerStore.setDopEnabled(dev.id, dacReportedDsd)
    await compatStore.refreshCompatState()
  }
</script>

<div class="settings-card">
  <header class="card-header">
    <h2>1. ĐẦU RA ÂM THANH (EXCLUSIVE &amp; SHARED TƯỜNG MINH THEO THIẾT BỊ)</h2>
    <p>
      Mặc định WASAPI Exclusive hoặc ASIO (Bit-perfect). Exclusive bỏ qua âm lượng Windows — kiểm
      tra âm lượng trên DAC trước khi phát.
    </p>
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
            {dev.name} {dev.is_default ? '(Mặc định)' : ''} {dev.is_wrapper ? '[Wrapper]' : ''}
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

  {#if playerStore.backend === 'wasapi_exclusive' && selectedDeviceInfo}
    <div class="field-row">
      <span class="field-label">Shared cho thiết bị này:</span>
      <div class="dop-row">
        <button
          type="button"
          class="btn-secondary"
          data-testid="toggle-device-shared"
          onclick={() => void toggleSharedForSelectedDevice()}
        >
          {isSelectedDeviceShared
            ? 'Đang BẬT WASAPI Shared — Không bit-perfect (Nhấn để về Exclusive)'
            : 'Đang TẮT Shared (Dùng WASAPI Exclusive Bit-perfect)'}
        </button>
      </div>
    </div>
  {/if}

  {#if playerStore.backend === 'asio' && !selectedDeviceInfo?.is_wrapper}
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
          disabled={Boolean(selectedDeviceInfo.is_wrapper) || isSelectedDeviceShared}
          onclick={() => requestDopToggle(selectedDeviceInfo)}
        >
          {#if selectedDeviceInfo.is_wrapper}
            DoP bị khóa (ASIO Wrapper)
          {:else if isSelectedDeviceShared}
            DoP bị khóa khi bật WASAPI Shared
          {:else}
            {selectedDeviceInfo.dop_enabled ? 'Đang BẬT DoP (Nhấn để tắt)' : 'Đang TẮT DoP (Nhấn để bật)'}
          {/if}
        </button>
        {#if selectedDeviceInfo.is_wrapper}
          <span class="wrapper-warn-tag">Driver cầu nối trung gian — không hỗ trợ DSD/DoP</span>
        {:else if selectedDeviceInfo.is_known_dop}
          <span class="known-dop-tag">Đã xác thực phần cứng (SHANLING ONIX Alpha XI1)</span>
        {/if}
      </div>
    </div>
  {/if}
</div>

{#if pendingDopDevice}
  <DopConfirmModal
    device={pendingDopDevice}
    onConfirm={(ok) => void confirmDopDialog(ok)}
  />
{/if}

<style>
  .settings-card { background: var(--bg-surface); border: 1px solid var(--border-hairline); border-radius: 6px; padding: 16px 18px; display: flex; flex-direction: column; gap: 14px; }
  .card-header h2 { margin: 0 0 4px; font-family: var(--font-display); font-size: 14px; letter-spacing: 0.05em; color: var(--accent-gold); }
  .card-header p { margin: 0; font-size: 12.5px; color: var(--text-secondary); }
  .field-row { display: flex; align-items: center; justify-content: space-between; gap: 14px; flex-wrap: wrap; }
  .field-label { font-size: 13px; color: var(--text-primary); font-weight: 500; }
  .segmented { display: inline-flex; border: 1px solid var(--border-hairline); border-radius: 4px; overflow: hidden; }
  .seg-btn { background: var(--bg-elevated); color: var(--text-secondary); border: none; padding: 6px 14px; font-size: 12.5px; cursor: pointer; }
  .seg-active { background: var(--accent-gold); color: #0b0d11; font-weight: 600; }
  .device-select-group { display: flex; gap: 8px; align-items: center; }
  .select-box { background: var(--bg-elevated); color: var(--text-primary); border: 1px solid var(--border-hairline); border-radius: 4px; padding: 6px 10px; font-size: 13px; min-width: 280px; }
  .dll-info { background: var(--bg-panel); padding: 8px 12px; border-radius: 4px; border: 1px solid var(--border-hairline); font-size: 12px; color: var(--text-secondary); display: flex; gap: 8px; align-items: center; }
  .dll-info code { font-family: var(--font-mono); color: var(--text-primary); }
  .dop-row { display: flex; align-items: center; gap: 10px; }
  .known-dop-tag { font-family: var(--font-mono); font-size: 11.5px; color: var(--badge-bp-fg); }
  .wrapper-warn-tag { font-family: var(--font-mono); font-size: 11.5px; color: var(--badge-warn-fg, #e6a817); }
  .btn-secondary { background: var(--bg-elevated); color: var(--text-primary); border: 1px solid var(--border-hairline); border-radius: 4px; padding: 6px 12px; font-size: 12.5px; cursor: pointer; }
  .btn-secondary:disabled { opacity: 0.5; cursor: not-allowed; }
</style>
