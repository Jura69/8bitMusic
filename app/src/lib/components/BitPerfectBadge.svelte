<script lang="ts">
  import type { BitPerfectDto } from '../api/types'
  import { buildBitPerfectBadgeModel, compatStore } from '../stores/compat.svelte'
  import { endpointVolumeStore } from '../stores/endpoint-volume.svelte'

  interface Props {
    status: BitPerfectDto
    placement?: 'up' | 'down'
  }

  let { status, placement = 'up' }: Props = $props()
  let open = $state(false)

  const badge = $derived(buildBitPerfectBadgeModel(status, compatStore.effectiveBackend))
  const isIdle = $derived(badge.isIdle)
  const badgeText = $derived(badge.badgeText)

  function togglePopover(): void {
    open = !open
  }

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
    class:bp-ok={status.ok}
    class:bp-idle={isIdle}
    class:bp-warn={!status.ok && !isIdle}
    aria-expanded={open}
    aria-haspopup="dialog"
    onclick={togglePopover}
    title="Nhấn để xem chi tiết trạng thái Bit-perfect"
  >
    {#if !isIdle}
      <span class="bp-dot" aria-hidden="true">{status.ok ? '●' : '▲'}</span>
    {/if}
    <span class="bp-text">{badgeText}</span>
  </button>

  {#if open}
    <div
      class="bp-popover"
      class:bp-popover-up={placement === 'up'}
      class:bp-popover-down={placement === 'down'}
      role="dialog"
      aria-label="Chi tiết trạng thái Bit-perfect"
      tabindex="-1"
    >
      <div class="bp-popover-header">
        <strong>
          {isIdle
            ? 'Chưa có phiên phát đang hoạt động'
            : status.ok
              ? 'Đường truyền Bit-perfect chuẩn xác'
              : 'Không đạt Bit-perfect'}
        </strong>
        <button
          type="button"
          class="bp-close"
          onclick={() => (open = false)}
          aria-label="Đóng bảng chi tiết"
        >
          ✕
        </button>
      </div>

      {#if status.reasons_vi.length > 0}
        <ul class="bp-reasons" class:bp-reasons-idle={isIdle}>
          {#each status.reasons_vi as reason (reason)}
            <li>{reason}</li>
          {/each}
        </ul>
      {:else}
        <p class="bp-clean">Mọi mẫu âm thanh gốc được truyền nguyên vẹn tới phần cứng DAC.</p>
      {/if}

      <div class="bp-invariants">
        <div>
          Volume phần mềm:
          <span>{status.software_volume_untouched ? 'Nguyên vẹn 100%' : 'Đã can thiệp'}</span>
        </div>
        {#if endpointVolumeStore.windowsVolumeLabel}
          <div>
            {endpointVolumeStore.windowsVolumeLabel}
            {#if endpointVolumeStore.status.endpoint_id && !endpointVolumeStore.isLocked}
              <button type="button" class="bp-lock" onclick={() => endpointVolumeStore.requestLock()}>
                Khóa 100%…
              </button>
            {/if}
          </div>
        {/if}
        <div>
          DSP / Resampler:
          <span>{status.dsp_bypassed ? 'Đã bỏ qua hoàn toàn' : 'Đang bật'}</span>
        </div>
      </div>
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
    padding: 4px 10px;
    border-radius: 4px;
    font-family: var(--font-mono);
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

  .bp-reasons-idle {
    color: var(--text-secondary);
  }

  .bp-reasons li {
    margin-bottom: 4px;
  }

  .bp-clean {
    margin: 0 0 10px;
    color: var(--badge-bp-fg);
  }

  .bp-invariants {
    border-top: 1px solid var(--border-hairline);
    padding-top: 8px;
    color: var(--text-secondary);
    font-family: var(--font-mono);
    font-size: 11.5px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .bp-invariants span {
    color: var(--text-primary);
  }
</style>
