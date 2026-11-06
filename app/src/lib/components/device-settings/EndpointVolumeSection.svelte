<script lang="ts">
  import { ENDPOINT_VOLUME_COPY_VI as COPY } from '../../api/copy/endpoint-volume-copy-vi'
  import { compatStore } from '../../stores/compat.svelte'
  import { endpointVolumeStore } from '../../stores/endpoint-volume.svelte'
  import { playerStore } from '../../stores/player.svelte'
  import AsioEndpointPairPicker from '../settings/AsioEndpointPairPicker.svelte'
  import InfoTip from '../ui/InfoTip.svelte'

  const s = $derived(endpointVolumeStore.status)
  const asioName = $derived(playerStore.backend === 'asio' ? playerStore.deviceId : null)
  const stateText = $derived(
    endpointVolumeStore.windowsVolumeLabel ??
      (compatStore.effectiveBackend === 'wasapi_shared' ? COPY.notApplicableShared : COPY.notApplicable),
  )
</script>

<section class="ev-section" aria-labelledby="ev-section-title">
  <h2 id="ev-section-title">
    {COPY.sectionTitle}
    <InfoTip text={COPY.sectionInfo} placement="down" />
  </h2>
  <div class="ev-row">
    <span class="ev-state">{stateText}</span>
    {#if s.endpoint_id}
      {#if endpointVolumeStore.isLocked}
        <button
          type="button"
          class="btn-secondary"
          disabled={endpointVolumeStore.busy}
          onclick={() => void endpointVolumeStore.setLock(false)}
        >
          {COPY.unlockButton}
        </button>
      {:else}
        <button type="button" class="btn-primary" onclick={() => endpointVolumeStore.requestLock()}>
          {COPY.lockButton}
        </button>
      {/if}
    {/if}
  </div>
  {#if asioName && s.integrity === 'unverified'}
    <AsioEndpointPairPicker {asioName} />
  {/if}
</section>

<style>
  .ev-section {
    background: var(--bg-surface);
    border: 1px solid var(--border-hairline);
    border-radius: 6px;
    padding: 14px 18px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .ev-section h2 {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin: 0;
    font-family: var(--font-display);
    font-size: 14px;
    color: var(--text-primary);
  }
  .ev-row {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }
  .ev-state {
    font-size: 12.5px;
    color: var(--text-secondary);
  }
  .btn-primary,
  .btn-secondary {
    border-radius: 4px;
    padding: 5px 12px;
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
</style>
