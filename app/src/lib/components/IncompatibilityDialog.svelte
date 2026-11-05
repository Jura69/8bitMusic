<script lang="ts">
  import { onMount } from 'svelte'
  import type { CompatAction, IncompatPayload } from '../api/types'
  import { buildIncompatDialogViewModel, compatStore } from '../stores/compat.svelte'

  interface Props {
    payload: IncompatPayload
    onAction?: (action: CompatAction) => void
    onDismiss?: () => void
  }

  let { payload, onAction, onDismiss }: Props = $props()
  let dialogEl = $state<HTMLDivElement | null>(null)
  const vm = $derived(buildIncompatDialogViewModel(payload))

  function getFocusableButtons(): HTMLButtonElement[] {
    if (!dialogEl) return []
    return Array.from(dialogEl.querySelectorAll<HTMLButtonElement>('button:not(:disabled)'))
  }

  function handleDismiss(): void {
    if (onDismiss) {
      onDismiss()
    } else {
      compatStore.dismissIncompat()
    }
  }

  function handleActionClick(action: CompatAction): void {
    if (onAction) {
      onAction(action)
    } else {
      void compatStore.applyAction(action, payload.device_id)
    }
  }

  function handleKeydown(e: KeyboardEvent): void {
    if (e.key === 'Escape') {
      e.preventDefault()
      e.stopPropagation()
      handleDismiss()
      return
    }
    if (e.key === 'Tab') {
      const buttons = getFocusableButtons()
      if (buttons.length === 0) return
      const first = buttons[0]
      const last = buttons[buttons.length - 1]
      const active = document.activeElement
      if (e.shiftKey) {
        if (active === first || !dialogEl?.contains(active)) {
          e.preventDefault()
          last.focus()
        }
      } else if (active === last || !dialogEl?.contains(active)) {
        e.preventDefault()
        first.focus()
      }
    }
  }

  onMount(() => {
    const buttons = getFocusableButtons()
    buttons[0]?.focus()
  })
</script>

<div
  class="incompat-backdrop"
  role="presentation"
  onkeydown={handleKeydown}
>
  <div
    bind:this={dialogEl}
    class="incompat-modal"
    role="alertdialog"
    aria-modal="true"
    aria-labelledby="incompat-dialog-title"
    aria-describedby="incompat-dialog-desc"
    tabindex="-1"
  >
    <header class="incompat-header">
      <span class="incompat-badge">⚠ KHÔNG TƯƠNG THÍCH ĐẦU RA</span>
      <button
        type="button"
        class="incompat-close"
        onclick={handleDismiss}
        aria-label="Đóng hộp thoại và giữ nguyên cài đặt (Esc)"
      >
        ✕
      </button>
    </header>

    <h3 id="incompat-dialog-title" class="incompat-title">
      Không thể phát ở chế độ hiện tại
    </h3>

    <p id="incompat-dialog-desc" class="incompat-message">
      {payload.message_vi}
    </p>

    {#if vm.showDetails}
      <div class="incompat-details">
        <span>Chi tiết kỹ thuật:</span>
        {#each vm.detailLines as line, idx (idx)}
          <code class="incompat-detail-line">{line}</code>
        {/each}
      </div>
    {/if}

    {#if vm.showVolumeWarning}
      <div class="incompat-volume-note" role="note">
        ⚠ {vm.volumeWarningVi}. Đổi chế độ hoặc thiết bị sẽ dừng phát và không tự phát lại.
      </div>
    {/if}

    <div class="incompat-actions">
      {#each vm.actionButtons as btn (btn.action)}
        <button
          type="button"
          class="action-btn"
          class:action-primary={btn.isPrimary}
          disabled={compatStore.busyAction !== null}
          data-action={btn.action}
          onclick={() => handleActionClick(btn.action)}
        >
          {btn.labelVi}
        </button>
      {/each}
      <button
        type="button"
        class="action-btn action-cancel"
        onclick={handleDismiss}
      >
        Đóng (Esc — giữ nguyên)
      </button>
    </div>
  </div>
</div>

<style>
  .incompat-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(5, 7, 11, 0.78);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 120;
    padding: 16px;
  }
  .incompat-modal {
    background: var(--bg-surface);
    border: 1px solid rgba(251, 191, 36, 0.55);
    border-radius: 8px;
    max-width: 520px;
    width: 100%;
    padding: 18px 20px;
    box-shadow: 0 20px 48px rgba(0, 0, 0, 0.75);
    display: flex;
    flex-direction: column;
    gap: 12px;
    color: var(--text-primary);
  }
  .incompat-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  .incompat-badge {
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 700;
    color: var(--badge-warn-fg);
    letter-spacing: 0.06em;
  }
  .incompat-close {
    background: transparent;
    border: none;
    color: var(--text-secondary);
    cursor: pointer;
    font-size: 14px;
    padding: 2px 6px;
  }
  .incompat-title {
    margin: 0;
    font-family: var(--font-display);
    font-size: 16px;
    color: var(--text-primary);
  }
  .incompat-message {
    margin: 0;
    font-size: 13.5px;
    line-height: 1.5;
    color: var(--text-primary);
  }
  .incompat-details {
    background: var(--bg-panel);
    border: 1px solid var(--border-hairline);
    border-radius: 4px;
    padding: 8px 10px;
    font-size: 12px;
    color: var(--text-secondary);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .incompat-details code {
    font-family: var(--font-mono);
    color: var(--accent-gold);
    word-break: break-word;
  }
  .incompat-volume-note {
    background: var(--badge-warn-bg);
    color: var(--badge-warn-fg);
    border: 1px solid rgba(251, 191, 36, 0.4);
    border-radius: 4px;
    padding: 8px 10px;
    font-size: 12px;
    line-height: 1.45;
  }
  .incompat-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 4px;
  }
  .action-btn {
    background: var(--bg-elevated);
    color: var(--text-primary);
    border: 1px solid var(--border-hairline);
    border-radius: 4px;
    padding: 7px 13px;
    font-size: 12.5px;
    font-weight: 500;
    cursor: pointer;
  }
  .action-btn:focus-visible {
    outline: 2px solid var(--accent-gold);
    outline-offset: 2px;
  }
  .action-primary {
    background: var(--accent-gold);
    color: #0b0d11;
    border-color: var(--accent-gold);
    font-weight: 700;
  }
  .action-cancel {
    color: var(--text-secondary);
  }
</style>
