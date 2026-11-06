<script lang="ts">
  import { BIT_PERFECT_COPY_VI } from '../api/copy/bit-perfect-copy-vi'
  import { COMMON_COPY_VI } from '../api/copy/common-copy-vi'
  import type { BitPerfectDto } from '../api/types'
  import { buildBitPerfectBadgeModel, compatStore } from '../stores/compat.svelte'
  import { endpointVolumeStore } from '../stores/endpoint-volume.svelte'
  import Icon from './ui/Icon.svelte'
  import InfoTip from './ui/InfoTip.svelte'
  import TechDetails from './ui/TechDetails.svelte'

  interface Props {
    status: BitPerfectDto
    placement?: 'up' | 'down'
  }

  let { status, placement = 'up' }: Props = $props()
  let open = $state(false)

  const copy = BIT_PERFECT_COPY_VI
  const badge = $derived(buildBitPerfectBadgeModel(status, compatStore.effectiveBackend))
  const techLines = $derived([
    status.software_volume_untouched ? copy.softwareVolumeUntouched : copy.softwareVolumeModified,
    status.dsp_bypassed ? copy.dspBypassed : copy.dspActive,
  ])

  function handleKeydown(e: KeyboardEvent): void {
    if (e.key === 'Escape' && open) {
      e.stopPropagation()
      open = false
    }
  }
</script>

<div class="bp-wrapper" onkeydown={handleKeydown} role="presentation">
  <button
    type="button"
    class="bp-badge"
    class:bp-ok={badge.variant === 'ok'}
    class:bp-idle={badge.variant === 'idle'}
    class:bp-warn={badge.variant === 'warn'}
    aria-expanded={open}
    aria-haspopup="dialog"
    aria-label={`${badge.badgeText}. ${copy.triggerAria}`}
    onclick={() => (open = !open)}
  >
    {#if !badge.isIdle}
      <span class="bp-dot" aria-hidden="true">{status.ok ? copy.dotOk : copy.dotWarn}</span>
    {/if}
    <span class="bp-text">{badge.badgeText}</span>
  </button>

  {#if open}
    <div
      class="bp-popover"
      class:bp-popover-up={placement === 'up'}
      class:bp-popover-down={placement === 'down'}
      role="dialog"
      aria-label={copy.popoverAria}
      tabindex="-1"
    >
      <div class="bp-popover-header">
        <strong class="bp-heading">
          {badge.headerText}
          {#if !badge.isIdle}
            <InfoTip text={copy.info} placement={placement === 'up' ? 'up' : 'down'} />
          {/if}
        </strong>
        <button type="button" class="bp-close" onclick={() => (open = false)} aria-label={COMMON_COPY_VI.close}>
          <Icon name="close" size={14} />
        </button>
      </div>

      {#if badge.reasons.length > 0}
        <ul class="bp-reasons">
          {#each badge.reasons as reason, idx (idx)}
            <li class:bp-safety={reason.safety}>
              <span>{reason.short}</span>
              {#if reason.info}
                <InfoTip text={reason.info} placement={placement === 'up' ? 'up' : 'down'} />
              {/if}
            </li>
          {/each}
        </ul>
      {/if}

      {#if endpointVolumeStore.windowsVolumeLabel}
        <div class="bp-volume">
          {endpointVolumeStore.windowsVolumeLabel}
          {#if endpointVolumeStore.status.endpoint_id && !endpointVolumeStore.isLocked}
            <button type="button" class="bp-lock" onclick={() => endpointVolumeStore.requestLock()}>
              {copy.lockButton}
            </button>
          {/if}
        </div>
      {/if}

      {#if !badge.isIdle}
        <TechDetails lines={techLines} />
      {/if}
    </div>
  {/if}
</div>

<style>
  .bp-wrapper {
    position: relative;
    display: inline-flex;
    align-items: center;
  }

  .bp-badge {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap;
    padding: 4px 10px;
    border-radius: 4px;
    font-family: var(--font-sans);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    border: 1px solid transparent;
    transition: border-color 0.15s ease;
  }

  .bp-ok {
    background: var(--badge-bp-bg);
    color: var(--badge-bp-fg);
    border-color: rgba(52, 211, 153, 0.45);
  }

  .bp-idle {
    background: var(--bg-surface);
    color: var(--text-secondary);
    border-color: var(--border-hairline);
  }

  .bp-warn {
    background: var(--badge-warn-bg);
    color: var(--badge-warn-fg);
    border-color: rgba(251, 191, 36, 0.45);
  }

  .bp-badge:focus-visible {
    outline: 2px solid var(--accent-gold);
    outline-offset: 2px;
  }

  .bp-popover {
    position: absolute;
    right: 0;
    width: 310px;
    background: var(--bg-surface);
    border: 1px solid var(--border-hairline);
    border-radius: 6px;
    padding: 12px;
    box-shadow: 0 12px 28px rgba(0, 0, 0, 0.65);
    z-index: 60;
    text-align: left;
    font-size: 12.5px;
    color: var(--text-primary);
  }
  .bp-popover-up { bottom: calc(100% + 10px); }
  .bp-popover-down { top: calc(100% + 10px); }

  .bp-popover-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: 8px;
    padding-bottom: 6px;
    border-bottom: 1px solid var(--border-hairline);
  }

  .bp-lock {
    margin-left: 8px;
    background: var(--accent-gold);
    color: #0b0d11;
    border: none;
    border-radius: 3px;
    padding: 1px 8px;
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
  }

  .bp-close {
    background: transparent;
    border: none;
    color: var(--text-secondary);
    cursor: pointer;
    font-size: 13px;
    padding: 2px 5px;
  }

  .bp-reasons {
    margin: 0 0 10px;
    padding-left: 18px;
    color: var(--badge-warn-fg);
  }

  .bp-reasons li {
    margin-bottom: 4px;
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .bp-reasons li.bp-safety {
    font-weight: 600;
  }

  .bp-heading {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .bp-volume {
    margin-bottom: 8px;
    color: var(--text-secondary);
  }
</style>
