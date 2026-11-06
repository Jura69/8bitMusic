<script lang="ts">
  import { buildSignalPathNodes } from '../api/signal-path-model'
  import { compatStore } from '../stores/compat.svelte'
  import { endpointVolumeStore } from '../stores/endpoint-volume.svelte'
  import { playerStore } from '../stores/player.svelte'

  const activeDeviceName = $derived.by(() => {
    const devId = playerStore.deviceId
    const found = devId
      ? playerStore.devices.find((d) => d.id === devId)
      : playerStore.devices.find((d) => d.is_default)
    return found?.name ?? null
  })

  const isIdle = $derived(
    !playerStore.bitPerfect.ok &&
      (playerStore.bitPerfect.reason_codes ?? []).includes('NO_ACTIVE_SESSION'),
  )

  const nodes = $derived(
    buildSignalPathNodes({
      sourceLabel: playerStore.sourceLabel ?? playerStore.track?.format_label ?? null,
      codec: playerStore.track?.codec ?? null,
      backend: compatStore.effectiveBackend,
      deviceLabel: playerStore.deviceLabel,
      deviceName: activeDeviceName,
      bitPerfect: playerStore.bitPerfect,
      specWarnings: playerStore.specWarnings,
      windowsVolumeLabel: endpointVolumeStore.windowsVolumeLabel,
    }),
  )
</script>

<section class="signal-path-panel" aria-label="Sơ đồ đường truyền tín hiệu âm thanh">
  <header class="sp-header">
    <span class="sp-title">ĐƯỜNG TRUYỀN TÍN HIỆU (SIGNAL PATH)</span>
    <span
      class="sp-summary"
      class:sp-summary-ok={playerStore.bitPerfect.ok}
      class:sp-summary-idle={isIdle}
    >
      {isIdle
        ? '— Chưa phát (chờ phiên âm thanh)'
        : playerStore.bitPerfect.ok
          ? '● Toàn chuỗi bảo toàn từng bit (Bit-perfect)'
          : '▲ Phát hiện mắt xích làm mất Bit-perfect'}
    </span>
  </header>

  <div class="sp-chain" role="list">
    {#each nodes as node, idx (node.id)}
      <div
        class="sp-node"
        class:sp-node-ok={node.status === 'ok'}
        class:sp-node-warn={node.status === 'warn'}
        class:sp-node-fault={node.fault}
        role="listitem"
        title={node.reasons_vi.length > 0 ? node.reasons_vi.join(' • ') : 'Đạt chuẩn Bit-perfect'}
        data-node-id={node.id}
        data-node-status={node.status}
      >
        <div class="sp-node-top">
          <span class="sp-step">0{idx + 1}. {node.title}</span>
          <span class="sp-indicator" aria-hidden="true">
            {node.status === 'ok' ? '●' : '▲'}
          </span>
        </div>

        <div class="sp-detail" title={node.detail}>{node.detail}</div>

        {#if node.fault && node.reasons_vi.length > 0}
          <div class="sp-fault-reasons" role="tooltip">
            {#each node.reasons_vi as reason (reason)}
              <div class="sp-fault-line">▲ {reason}</div>
            {/each}
          </div>
        {/if}
      </div>

      {#if idx < nodes.length - 1}
        <span class="sp-arrow" aria-hidden="true">→</span>
      {/if}
    {/each}
  </div>
</section>

<style>
  .signal-path-panel {
    background: var(--bg-panel);
    border: 1px solid var(--border-hairline);
    border-radius: 6px;
    padding: 14px 18px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .sp-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }

  .sp-title {
    font-family: var(--font-display);
    font-size: 12px;
    letter-spacing: 0.08em;
    color: var(--text-secondary);
  }

  .sp-summary {
    font-family: var(--font-mono);
    font-size: 11.5px;
    color: var(--badge-warn-fg);
  }

  .sp-summary-ok {
    color: var(--badge-bp-fg);
  }

  .sp-summary-idle {
    color: var(--text-secondary);
  }

  .sp-chain {
    display: grid;
    grid-template-columns: 1fr auto 1fr auto 1fr auto 1fr auto 1fr;
    align-items: stretch;
    gap: 8px;
  }

  .sp-node {
    border-radius: 5px;
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    border: 1px solid var(--border-hairline);
    transition: border-color 120ms ease;
  }

  .sp-node:focus-visible {
    outline: 2px solid var(--accent-gold);
    outline-offset: 2px;
  }

  .sp-node-ok {
    background: var(--badge-bp-bg);
    border-color: rgba(52, 211, 153, 0.45);
    color: var(--badge-bp-fg);
  }

  .sp-node-warn {
    background: var(--badge-warn-bg);
    border-color: rgba(251, 191, 36, 0.45);
    color: var(--badge-warn-fg);
  }

  .sp-node-fault {
    border-width: 1.5px;
    border-color: var(--badge-warn-fg);
  }

  .sp-node-top {
    display: flex;
    justify-content: space-between;
    align-items: center;
    font-family: var(--font-display);
    font-size: 12px;
    font-weight: 700;
    letter-spacing: 0.04em;
  }

  .sp-detail {
    font-family: var(--font-mono);
    font-size: 11.5px;
    color: var(--text-primary);
    word-break: break-word;
    font-variant-numeric: tabular-nums;
  }

  .sp-fault-reasons {
    margin-top: 2px;
    padding-top: 5px;
    border-top: 1px solid rgba(251, 191, 36, 0.35);
    font-size: 11px;
    color: var(--badge-warn-fg);
  }

  .sp-arrow {
    display: flex;
    align-items: center;
    justify-content: center;
    font-family: var(--font-mono);
    font-size: 15px;
    color: var(--text-muted);
  }
</style>
