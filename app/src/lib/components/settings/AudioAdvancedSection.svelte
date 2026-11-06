<script lang="ts">
  import { SETTINGS_COPY_VI as COPY } from '../../api/copy/settings-copy-vi'
  import type { DsdModeChoice, OutputDeviceDto } from '../../api/types'
  import { compatStore } from '../../stores/compat.svelte'
  import { playerStore } from '../../stores/player.svelte'
  import DopConfirmModal from '../device-settings/DopConfirmModal.svelte'
  import InfoTip from '../ui/InfoTip.svelte'

  let pendingDopDevice = $state<OutputDeviceDto | null>(null)

  const device = $derived(
    playerStore.devices.find((d) => d.id === (playerStore.deviceId ?? compatStore.effectiveDeviceId)) ??
      playerStore.devices.find((d) => d.is_default) ??
      null,
  )
  const isShared = $derived(Boolean(device && compatStore.isSharedForDevice(device.id)))

  async function setDsdMode(mode: DsdModeChoice): Promise<void> {
    if (mode === playerStore.dsdMode) return
    await playerStore.selectOutput(playerStore.backend, playerStore.deviceId, mode)
    await compatStore.refreshCompatState()
  }

  function requestDopToggle(dev: OutputDeviceDto): void {
    if (dev.is_wrapper) return
    if (dev.dop_enabled) {
      void playerStore.setDopEnabled(dev.id, false)
    } else {
      pendingDopDevice = dev
    }
  }

  async function confirmDop(dacReportedDsd: boolean): Promise<void> {
    const dev = pendingDopDevice
    pendingDopDevice = null
    if (!dev || dev.is_wrapper) return
    await playerStore.setDopEnabled(dev.id, dacReportedDsd)
    await compatStore.refreshCompatState()
  }
</script>

<details class="advanced">
  <summary>{COPY.advanced}</summary>
  <div class="advanced-body">
    {#if playerStore.backend === 'asio' && !device?.is_wrapper}
      <div class="field">
        <span class="field-label">
          {COPY.dsdModeLabel}
          <InfoTip text={COPY.dsdModeInfo} />
        </span>
        <div class="segmented" role="group" aria-label={COPY.dsdModeLabel}>
          <button
            type="button"
            class="seg-btn"
            aria-pressed={playerStore.dsdMode === 'native'}
            onclick={() => void setDsdMode('native')}
          >
            {COPY.dsdNative}
          </button>
          <button
            type="button"
            class="seg-btn"
            aria-pressed={playerStore.dsdMode === 'dop'}
            onclick={() => void setDsdMode('dop')}
          >
            {COPY.dsdDop}
          </button>
        </div>
      </div>
    {/if}

    {#if device}
      <div class="field">
        <span class="field-label">{COPY.dopToggleLabel}</span>
        <div class="dop-row">
          <button
            type="button"
            class="btn-secondary"
            aria-pressed={device.dop_enabled}
            disabled={Boolean(device.is_wrapper) || isShared}
            onclick={() => requestDopToggle(device)}
          >
            {#if device.is_wrapper}
              {COPY.dopLockedWrapper}
            {:else if isShared}
              {COPY.dopLockedShared}
            {:else}
              {device.dop_enabled ? COPY.dopOn : COPY.dopOff}
            {/if}
          </button>
          {#if device.is_wrapper}
            <span class="tag-warn">{COPY.wrapperNoDsd}</span>
          {:else if device.is_known_dop}
            <span class="tag-ok">{COPY.knownDopDevice}</span>
          {/if}
        </div>
      </div>
    {/if}
  </div>
</details>

{#if pendingDopDevice}
  <DopConfirmModal device={pendingDopDevice} onConfirm={(ok) => void confirmDop(ok)} />
{/if}

<style>
  .advanced {
    border: 1px solid var(--border-hairline);
    border-radius: 6px;
    background: var(--bg-surface);
    padding: 10px 14px;
  }
  .advanced summary {
    cursor: pointer;
    font-family: var(--font-display);
    font-size: 13.5px;
    color: var(--text-secondary);
  }
  .advanced-body {
    display: flex;
    flex-direction: column;
    gap: 14px;
    margin-top: 12px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .field-label {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 13px;
    color: var(--text-primary);
  }
  .segmented {
    display: inline-flex;
    gap: 4px;
  }
  .seg-btn,
  .btn-secondary {
    border-radius: 4px;
    padding: 5px 12px;
    font-size: 12.5px;
    background: var(--bg-elevated);
    color: var(--text-primary);
    border: 1px solid var(--border-hairline);
    cursor: pointer;
  }
  .seg-btn[aria-pressed='true'] {
    border-color: var(--accent-gold);
    color: var(--accent-gold);
    font-weight: 600;
  }
  .btn-secondary:disabled {
    opacity: 0.55;
    cursor: not-allowed;
  }
  .dop-row {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }
  .tag-warn {
    font-size: 12px;
    color: var(--badge-warn-fg);
  }
  .tag-ok {
    font-size: 12px;
    color: var(--badge-bp-fg);
  }
</style>
