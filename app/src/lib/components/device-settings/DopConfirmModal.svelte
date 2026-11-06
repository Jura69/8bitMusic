<script lang="ts">
  import { SAFETY_COPY_VI } from '../../api/copy/safety-copy-vi'
  import { DOP_CONFIRM_COPY_VI } from '../../api/copy/settings-copy-vi'
  import type { OutputDeviceDto } from '../../api/types'
  import InfoTip from '../ui/InfoTip.svelte'

  interface Props {
    device: OutputDeviceDto
    onConfirm: (dacReportedDsd: boolean) => void
  }

  let { device, onConfirm }: Props = $props()
</script>

<div class="dop-modal-backdrop" role="dialog" aria-modal="true" aria-label={DOP_CONFIRM_COPY_VI.aria}>
  <div class="dop-modal">
    <h3>
      {DOP_CONFIRM_COPY_VI.title}
      <InfoTip text={DOP_CONFIRM_COPY_VI.info} placement="down" />
    </h3>
    <p>{DOP_CONFIRM_COPY_VI.body(device.name)}</p>
    <p class="dop-safety" role="note">{SAFETY_COPY_VI.dopOnlyForDsdCapableDac}</p>
    <div class="dop-modal-actions">
      <button type="button" class="btn-secondary" onclick={() => onConfirm(false)}>
        {DOP_CONFIRM_COPY_VI.decline}
      </button>
      <button type="button" class="btn-primary" onclick={() => onConfirm(true)}>
        {DOP_CONFIRM_COPY_VI.confirm}
      </button>
    </div>
  </div>
</div>

<style>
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
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0 0 8px;
    color: var(--badge-warn-fg);
  }

  .dop-modal p {
    font-size: 13px;
    color: var(--text-secondary);
    margin: 0 0 14px;
  }

  .dop-modal .dop-safety {
    color: var(--badge-warn-fg);
    padding: 6px 8px;
    border-left: 3px solid var(--badge-warn-fg);
    background: var(--badge-warn-bg);
    border-radius: 3px;
  }

  .dop-modal-actions {
    display: flex;
    gap: 8px;
    justify-content: flex-end;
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
</style>
