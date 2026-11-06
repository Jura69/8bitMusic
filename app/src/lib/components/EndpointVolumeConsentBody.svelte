<script lang="ts">
  import { ENDPOINT_VOLUME_COPY_VI } from '../api/copy/endpoint-volume-copy-vi'
  import { SAFETY_COPY_VI } from '../api/copy/safety-copy-vi'
  import { splitErrorDetail } from '../api/error-detail-split'
  import type { EndpointVolumeStatusDto } from '../api/types'
  import InfoTip from './ui/InfoTip.svelte'
  import TechDetails from './ui/TechDetails.svelte'

  interface Props {
    status: EndpointVolumeStatusDto
    titleId: string
    busy: boolean
    error: string | null
    laterLabel: string
    lockDisabled?: boolean
    lockFirst?: boolean
    focusLater?: boolean
    clickGuard?: () => boolean
    onLock: () => void
    onDecline: () => void
    onLater: () => void
  }

  let {
    status,
    titleId,
    busy,
    error,
    laterLabel,
    lockDisabled = false,
    lockFirst = false,
    focusLater = false,
    clickGuard = () => false,
    onLock,
    onDecline,
    onLater,
  }: Props = $props()

  const copy = ENDPOINT_VOLUME_COPY_VI
  const deviceName = $derived(status.name ?? copy.fallbackDeviceName)
  const levelText = $derived(
    status.muted ? copy.consentLevelMuted : copy.consentLevelPercent(String(status.percent ?? '?')),
  )
  const errorParts = $derived(splitErrorDetail(error))

  function guarded(action: () => void): () => void {
    return () => {
      if (!clickGuard()) action()
    }
  }

  function autofocus(node: HTMLElement, enabled: boolean): void {
    if (enabled) node.focus()
  }
</script>

<div class="ev-consent">
  <h3 id={titleId}>{copy.consentTitle(deviceName)}</h3>
  <p class="ev-level">
    {levelText}
    <InfoTip text={copy.consentInfo} placement="down" />
  </p>
  <p class="ev-safety" role="note">{SAFETY_COPY_VI.lowerDacBeforeLock}</p>
  <p class="ev-safety" role="note">{SAFETY_COPY_VI.laptopSpeakersDoNotLock}</p>
  {#if errorParts.messages.length > 0}
    <div class="ev-error" role="alert">
      {#each errorParts.messages as message, idx (idx)}
        <p>{message}</p>
      {/each}
      {#if errorParts.details.length > 0}
        <TechDetails lines={errorParts.details} />
      {/if}
    </div>
  {/if}
  <div class="ev-actions" class:ev-actions-start={lockFirst}>
    {#if lockFirst}
      <button type="button" class="btn-primary" disabled={busy || lockDisabled} onclick={guarded(onLock)}>
        {copy.consentConfirm(deviceName)}
      </button>
    {/if}
    <button type="button" class="btn-ghost" use:autofocus={focusLater} onclick={guarded(onLater)}>{laterLabel}</button>
    <button type="button" class="btn-secondary" disabled={busy} onclick={guarded(onDecline)}>
      {copy.consentDecline}
    </button>
    {#if !lockFirst}
      <button type="button" class="btn-primary" disabled={busy || lockDisabled} onclick={guarded(onLock)}>
        {copy.consentConfirm(deviceName)}
      </button>
    {/if}
  </div>
</div>

<style>
  .ev-consent h3 {
    margin: 0 0 8px;
    color: var(--badge-warn-fg);
  }
  .ev-consent p {
    font-size: 13px;
    color: var(--text-secondary);
    margin: 0 0 10px;
  }
  .ev-level {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .ev-consent .ev-safety {
    color: var(--badge-warn-fg);
    padding: 6px 8px;
    border-left: 3px solid var(--badge-warn-fg);
    background: var(--badge-warn-bg);
    border-radius: 3px;
  }
  .ev-error p {
    color: var(--badge-err-fg);
  }
  .ev-actions {
    display: flex;
    gap: 8px;
    justify-content: flex-end;
    flex-wrap: wrap;
    margin-top: 6px;
  }
  .ev-actions-start {
    justify-content: flex-start;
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
  .btn-primary:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
  .btn-secondary,
  .btn-ghost {
    background: var(--bg-elevated);
    color: var(--text-primary);
    border: 1px solid var(--border-hairline);
    border-radius: 4px;
    padding: 6px 12px;
    font-size: 12.5px;
    cursor: pointer;
  }
  .btn-ghost {
    background: transparent;
  }
</style>
