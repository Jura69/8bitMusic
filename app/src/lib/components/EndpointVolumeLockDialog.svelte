<script lang="ts">
  import { ENDPOINT_VOLUME_COPY_VI } from '../api/copy/endpoint-volume-copy-vi'
  import { endpointVolumeStore } from '../stores/endpoint-volume.svelte'
  import EndpointVolumeConsentBody from './EndpointVolumeConsentBody.svelte'

  function handleKeydown(e: KeyboardEvent): void {
    if (e.key === 'Escape') {
      e.preventDefault()
      e.stopPropagation()
      endpointVolumeStore.dismissConsent()
    } else if (e.key === 'Enter') {
      e.preventDefault()
      e.stopPropagation()
    }
  }
</script>

<div
  class="ev-backdrop"
  role="dialog"
  aria-modal="true"
  aria-labelledby="ev-title"
  tabindex="-1"
  onkeydown={handleKeydown}
>
  <div class="ev-modal">
    <EndpointVolumeConsentBody
      status={endpointVolumeStore.status}
      titleId="ev-title"
      busy={endpointVolumeStore.busy}
      error={endpointVolumeStore.error}
      laterLabel={ENDPOINT_VOLUME_COPY_VI.consentLater}
      onLock={() => void endpointVolumeStore.setLock(true)}
      onDecline={() => void endpointVolumeStore.setLock(false)}
      onLater={() => endpointVolumeStore.dismissConsent()}
    />
  </div>
</div>

<style>
  .ev-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.72);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 120;
  }
  .ev-modal {
    background: var(--bg-surface);
    border: 1px solid var(--accent-gold);
    border-radius: 6px;
    padding: 18px 20px;
    max-width: 480px;
    color: var(--text-primary);
  }
</style>
