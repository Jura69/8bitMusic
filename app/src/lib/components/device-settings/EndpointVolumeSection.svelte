<script lang="ts">
  import { endpointVolumeStore } from '../../stores/endpoint-volume.svelte'
  import { playerStore } from '../../stores/player.svelte'

  const s = $derived(endpointVolumeStore.status)
  const asioName = $derived(playerStore.backend === 'asio' ? playerStore.deviceId : null)
  let selected = $state('')

  async function openLinkPicker(): Promise<void> {
    await endpointVolumeStore.loadChoices()
  }

  async function saveLink(): Promise<void> {
    if (!asioName) return
    await endpointVolumeStore.link(asioName, selected || null)
  }
</script>

<section class="ev-section" aria-label="Khóa volume Windows">
  <h2>Volume Windows (đường tín hiệu)</h2>
  <p class="ev-help">
    Volume Windows giảm tín hiệu sau 8bitMusic, kể cả khi phát ASIO/Exclusive. Giữ ở 100% và chỉnh
    âm lượng trên DAC để tín hiệu nguyên vẹn.
  </p>
  <div class="ev-row">
    <span class="ev-state">{endpointVolumeStore.windowsVolumeLabel ?? 'Không áp dụng cho đầu ra này'}</span>
    {#if s.endpoint_id}
      {#if endpointVolumeStore.isLocked}
        <button
          type="button"
          class="btn-secondary"
          disabled={endpointVolumeStore.busy}
          onclick={() => void endpointVolumeStore.setLock(false)}
        >
          Bỏ khóa thiết bị này
        </button>
      {:else}
        <button type="button" class="btn-primary" onclick={() => endpointVolumeStore.requestLock()}>
          Khóa volume Windows 100%…
        </button>
      {/if}
    {/if}
  </div>
  {#if asioName && s.integrity === 'unverified'}
    <div class="ev-row">
      <span>Ghép driver “{asioName}” với thiết bị Windows:</span>
      {#if endpointVolumeStore.choices.length === 0}
        <button type="button" class="btn-secondary" onclick={() => void openLinkPicker()}>
          Chọn thiết bị…
        </button>
      {:else}
        <select bind:value={selected} aria-label="Thiết bị Windows tương ứng">
          <option value="">— Chọn —</option>
          {#each endpointVolumeStore.choices as c (c.id)}
            <option value={c.id}>{c.name}</option>
          {/each}
        </select>
        <button type="button" class="btn-primary" disabled={!selected} onclick={() => void saveLink()}>
          Ghép
        </button>
      {/if}
    </div>
  {/if}
</section>

<style>
  .ev-section {
    background: var(--bg-panel);
    border: 1px solid var(--border-hairline);
    border-radius: 6px;
    padding: 14px 16px;
  }
  .ev-section h2 {
    margin: 0 0 6px;
    font-size: 14px;
  }
  .ev-help {
    margin: 0 0 10px;
    font-size: 12.5px;
    color: var(--text-secondary);
  }
  .ev-row {
    display: flex;
    gap: 10px;
    align-items: center;
    flex-wrap: wrap;
    font-size: 12.5px;
    margin-top: 6px;
  }
  .ev-state {
    font-family: var(--font-mono);
  }
  .btn-primary {
    background: var(--accent-gold);
    color: #0b0d11;
    border: 1px solid var(--accent-gold);
    border-radius: 4px;
    padding: 5px 12px;
    font-weight: 600;
    font-size: 12px;
    cursor: pointer;
  }
  .btn-secondary {
    background: var(--bg-elevated);
    color: var(--text-primary);
    border: 1px solid var(--border-hairline);
    border-radius: 4px;
    padding: 5px 12px;
    font-size: 12px;
    cursor: pointer;
  }
</style>
