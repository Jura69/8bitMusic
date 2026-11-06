<script lang="ts">
  import { onMount } from 'svelte'
  import { SETUP_COPY_VI as COPY } from '../../api/copy/setup-copy-vi'
  import type { OutputMode } from '../../api/types'
  import { endpointVolumeStore } from '../../stores/endpoint-volume.svelte'
  import { canLockInVolumeStep, setupWizardStore, volumeStepState } from '../../stores/setup-wizard.svelte'
  import EndpointVolumeConsentBody from '../EndpointVolumeConsentBody.svelte'
  import AsioEndpointPairPicker from '../settings/AsioEndpointPairPicker.svelte'
  import InfoTip from '../ui/InfoTip.svelte'

  interface Props {
    mode: OutputMode | null
    expectedEndpointId: string | null
    asioDriver: string | null
    onPaired: () => void
  }

  let { mode, expectedEndpointId, asioDriver, onPaired }: Props = $props()

  const POLL_MS = 400
  const MAX_WAIT_MS = 4000
  let waitedOut = $state(false)

  const stepState = $derived(
    volumeStepState({
      mode,
      modeApplied: setupWizardStore.modeApplied,
      expectedEndpointId,
      status: endpointVolumeStore.status,
      waitedOut,
    }),
  )
  const lockAllowed = $derived(canLockInVolumeStep(stepState, endpointVolumeStore.status, expectedEndpointId))

  onMount(() => {
    let cancelled = false
    const started = Date.now()
    const poll = async (): Promise<void> => {
      while (!cancelled && Date.now() - started < MAX_WAIT_MS) {
        await endpointVolumeStore.refreshStatus()
        if (endpointVolumeStore.status.endpoint_id === expectedEndpointId) return
        await new Promise((resolve) => setTimeout(resolve, POLL_MS))
      }
      if (!cancelled) waitedOut = true
    }
    void poll()
    return () => {
      cancelled = true
    }
  })

  function swallowEnter(e: KeyboardEvent): void {
    if (e.key === 'Enter') {
      e.preventDefault()
      e.stopPropagation()
    }
  }
</script>

<div class="volume-step" role="presentation" onkeydown={swallowEnter}>
  {#if stepState === 'ready'}
    <EndpointVolumeConsentBody
      status={endpointVolumeStore.status}
      titleId="setup-step-title"
      busy={endpointVolumeStore.busy}
      error={endpointVolumeStore.error}
      laterLabel={COPY.skip}
      lockDisabled={!lockAllowed}
      lockFirst
      focusLater
      clickGuard={() => setupWizardStore.clickGuardActive()}
      onLock={() => {
        if (lockAllowed) void endpointVolumeStore.setLock(true)
      }}
      onDecline={() => void endpointVolumeStore.setLock(false).then(() => setupWizardStore.next())}
      onLater={() => setupWizardStore.skipVolume(() => endpointVolumeStore.dismissConsent(expectedEndpointId))}
    />
  {:else}
    <h2 id="setup-step-title" class="step-title">{COPY.volumeTitle}</h2>
    {#if stepState === 'checking'}
      <p class="step-note" role="status">{COPY.volumeChecking}</p>
    {:else if stepState === 'mismatch'}
      <p class="step-note">
        {COPY.volumeOtherDevice(endpointVolumeStore.status.name ?? '')}
        <InfoTip text={COPY.volumeOtherDeviceInfo} />
      </p>
    {:else if stepState === 'unavailable'}
      <p class="step-note">
        {COPY.volumeUnavailable}
        <InfoTip text={COPY.volumeModeSkippedInfo} />
      </p>
    {:else if stepState === 'fine'}
      <p class="step-note step-ok">{COPY.volumeAlreadyFine}</p>
    {:else if stepState === 'shared'}
      <p class="step-note">{COPY.volumeSharedNotNeeded}</p>
    {:else if stepState === 'asio_unpaired'}
      <p class="step-note">
        {COPY.volumeAsioUnpaired}
        <InfoTip text={COPY.volumeAsioUnpairedInfo} />
      </p>
      {#if asioDriver}
        <AsioEndpointPairPicker asioName={asioDriver} {onPaired} />
      {/if}
    {:else if stepState === 'mode_skipped'}
      <p class="step-note">
        {COPY.volumeModeSkipped}
        <InfoTip text={COPY.volumeModeSkippedInfo} />
      </p>
    {/if}
    <div class="step-actions">
      <button
        type="button"
        class="btn-primary"
        onclick={() => {
          if (!setupWizardStore.clickGuardActive()) {
            setupWizardStore.skipVolume(() => endpointVolumeStore.dismissConsent(expectedEndpointId))
          }
        }}
      >
        {stepState === 'checking' ? COPY.skip : COPY.next}
      </button>
    </div>
  {/if}
</div>

<style>
  .volume-step {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .step-title {
    margin: 0;
    font-family: var(--font-display);
    font-size: 18px;
    color: var(--text-primary);
  }
  .step-note {
    display: flex;
    align-items: center;
    gap: 4px;
    margin: 0;
    font-size: 13px;
    color: var(--text-secondary);
  }
  .step-ok {
    color: var(--badge-bp-fg);
  }
  .step-actions {
    display: flex;
    justify-content: flex-end;
  }
  .btn-primary {
    border-radius: 4px;
    padding: 7px 16px;
    font-size: 13px;
    font-weight: 600;
    background: var(--accent-gold);
    color: #0b0d11;
    border: 1px solid var(--accent-gold);
    cursor: pointer;
  }
</style>
