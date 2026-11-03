<script lang="ts">
  import type { OutputDeviceDto } from '../../api/types'

  interface Props {
    device: OutputDeviceDto
    onConfirm: (dacReportedDsd: boolean) => void
  }

  let { device, onConfirm }: Props = $props()
</script>

<div class="dop-modal-backdrop" role="dialog" aria-modal="true" aria-label="Xác nhận DoP">
  <div class="dop-modal">
    <h3>DAC của bạn có báo DSD không?</h3>
    <p>
      Khung DoP chứa từ mã <code>0x05 / 0xFA</code> ở byte cao nhất. Chỉ bật DoP cho
      <strong>{device.name}</strong> nếu DAC hỗ trợ giải mã DoP thật sự; nếu không
      sẽ gây tiếng ồn tần số cao.
    </p>
    <div class="dop-modal-actions">
      <button type="button" class="btn-primary" onclick={() => onConfirm(true)}>
        Có, DAC báo DSD (Bật DoP)
      </button>
      <button type="button" class="btn-secondary" onclick={() => onConfirm(false)}>
        Không — Tắt DoP ngay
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
    margin: 0 0 8px;
    color: var(--badge-warn-fg);
  }

  .dop-modal p {
    font-size: 13px;
    color: var(--text-secondary);
    margin: 0 0 14px;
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
