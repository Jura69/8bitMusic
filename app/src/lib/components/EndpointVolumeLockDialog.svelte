<script lang="ts">
  import { endpointVolumeStore } from '../stores/endpoint-volume.svelte'

  const s = $derived(endpointVolumeStore.status)
  const levelText = $derived(s.muted ? 'đang tắt tiếng' : `đang ở ${s.percent ?? '?'}%`)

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
    <h3 id="ev-title">Khóa volume Windows ở 100% cho {s.name ?? 'thiết bị này'}?</h3>
    <p>
      Volume Windows của thiết bị {levelText} và đang <strong>giảm tín hiệu sau 8bitMusic</strong>,
      kể cả khi phát ASIO/Exclusive. Khóa ở 100% giữ tín hiệu nguyên vẹn tới DAC.
    </p>
    <p class="ev-warn">
      Khóa 100% sẽ làm âm thanh <strong>to hơn đáng kể</strong>. Hãy
      <strong>hạ volume trên DAC xuống thấp trước</strong>, rồi chỉnh lại trên DAC (chế độ volume
      của DAC, không phải nút điều khiển volume máy tính).
    </p>
    <p class="ev-note">
      App khác phát qua thiết bị này cũng ở 100% — chỉnh riêng bằng Volume Mixer của Windows.
      Thiết bị không có núm volume riêng (loa laptop) nên chọn “Không khóa”.
    </p>
    {#if endpointVolumeStore.error}
      <p class="ev-error" role="alert">{endpointVolumeStore.error}</p>
    {/if}
    <div class="ev-actions">
      <button
        type="button"
        class="btn-primary"
        disabled={endpointVolumeStore.busy}
        onclick={() => void endpointVolumeStore.setLock(true)}
      >
        Tôi đã hạ volume DAC — Khóa 100%
      </button>
      <button
        type="button"
        class="btn-secondary"
        disabled={endpointVolumeStore.busy}
        onclick={() => void endpointVolumeStore.setLock(false)}
      >
        Không khóa thiết bị này
      </button>
      <button type="button" class="btn-ghost" onclick={() => endpointVolumeStore.dismissConsent()}>
        Để sau
      </button>
    </div>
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
  .ev-modal h3 {
    margin: 0 0 8px;
    color: var(--badge-warn-fg);
  }
  .ev-modal p {
    font-size: 13px;
    color: var(--text-secondary);
    margin: 0 0 10px;
  }
  .ev-warn {
    color: var(--badge-warn-fg);
  }
  .ev-error {
    color: var(--badge-err-fg);
  }
  .ev-actions {
    display: flex;
    gap: 8px;
    justify-content: flex-end;
    flex-wrap: wrap;
    margin-top: 6px;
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
