<script lang="ts">
  import { formatDurationMs, formatSignalChain } from '../api/types'
  import { playerStore } from '../stores/player.svelte'
  import BitPerfectBadge from './BitPerfectBadge.svelte'

  let showSpecWarn = $state(false)

  const hasSpecWarning = $derived(
    playerStore.specWarnings.length > 0 || Boolean(playerStore.track?.spec_mismatch),
  )

  const warningMessages = $derived(
    playerStore.specWarnings.length > 0
      ? playerStore.specWarnings
      : playerStore.track?.spec_mismatch
        ? ['Thông số header không khớp với dữ liệu âm thanh đo thực tế']
        : [],
  )

  function handleSeekChange(e: Event): void {
    const target = e.currentTarget as HTMLInputElement
    void playerStore.seek(Number(target.value))
  }

  function handleVolumeInput(e: Event): void {
    const target = e.currentTarget as HTMLInputElement
    void playerStore.setVolume(Number(target.value))
  }
</script>

<footer class="now-playing-bar" aria-label="Thanh điều khiển đang phát">
  <div class="np-track-meta">
    {#if playerStore.track}
      <div class="np-title" title={playerStore.track.title}>{playerStore.track.title}</div>
      <div class="np-sub">
        <span>{playerStore.track.artist || 'Nghệ sĩ chưa rõ'}</span>
        <span class="np-sep">•</span>
        <span>{playerStore.track.album || 'Album chưa rõ'}</span>
      </div>
    {:else}
      <div class="np-title np-idle">Chưa chọn bài phát</div>
      <div class="np-sub">Chọn một bài hát từ thư viện hoặc playlist</div>
    {/if}

    <div class="np-signal-row">
      <span class="np-signal-chain">
        {formatSignalChain(playerStore.sourceLabel, playerStore.deviceLabel)}
      </span>
      {#if hasSpecWarning}
        <div class="np-warn-wrap">
          <button
            type="button"
            class="np-spec-warn-btn"
            aria-expanded={showSpecWarn}
            onclick={() => (showSpecWarn = !showSpecWarn)}
            title="Cảnh báo sai lệch thông số Header so với luồng âm thanh thực"
          >
            ⚠ Cảnh báo Spec
          </button>
          {#if showSpecWarn}
            <div class="np-warn-popover" role="tooltip">
              {#each warningMessages as msg (msg)}
                <div>{msg}</div>
              {/each}
            </div>
          {/if}
        </div>
      {/if}
    </div>
  </div>

  <div class="np-transport">
    <div class="np-buttons">
      <button
        type="button"
        class="np-btn"
        onclick={() => void playerStore.previous()}
        aria-label="Bài trước"
      >
        ⏮
      </button>
      <button
        type="button"
        class="np-btn np-btn-primary"
        onclick={() => void playerStore.togglePlayPause()}
        aria-label={playerStore.state === 'playing' ? 'Tạm dừng' : 'Phát'}
      >
        {playerStore.state === 'playing' ? '⏸' : '▶'}
      </button>
      <button
        type="button"
        class="np-btn"
        onclick={() => void playerStore.next()}
        aria-label="Bài tiếp theo"
      >
        ⏭
      </button>
      <button
        type="button"
        class="np-btn"
        onclick={() => void playerStore.stop()}
        aria-label="Dừng phát"
      >
        ⏹
      </button>
    </div>

    <div class="np-seek-row">
      <span class="np-time">{formatDurationMs(playerStore.positionMs)}</span>
      <input
        type="range"
        class="np-seek-slider"
        min="0"
        max={Math.max(1, playerStore.durationMs)}
        value={playerStore.positionMs}
        onchange={handleSeekChange}
        aria-label="Vị trí phát nhạc"
      />
      <span class="np-time">{formatDurationMs(playerStore.durationMs)}</span>
    </div>
  </div>

  <div class="np-right">
    <BitPerfectBadge status={playerStore.bitPerfect} />

    <div class="np-volume">
      {#if !playerStore.volumeCaps.locked}
        <label class="np-vol-slider-wrap">
          <span class="np-vol-db">{playerStore.volumeDb.toFixed(1)} dB</span>
          <input
            type="range"
            min={playerStore.volumeCaps.min_db ?? -60}
            max={playerStore.volumeCaps.max_db ?? 0}
            step={playerStore.volumeCaps.step_db ?? 0.5}
            value={playerStore.volumeDb}
            oninput={handleVolumeInput}
            aria-label="Âm lượng phần cứng DAC (dB)"
          />
        </label>
      {:else}
        <span class="np-vol-locked" title={playerStore.volumeCaps.reason_code ?? ''}>
          Volume: khóa 100% — chỉnh trên DAC/amp
        </span>
      {/if}
    </div>
  </div>
</footer>

<style>
  .now-playing-bar {
    display: grid;
    grid-template-columns: 1.2fr 1.4fr 1.1fr;
    align-items: center;
    gap: 16px;
    padding: 10px 18px;
    background: var(--bg-panel);
    border-top: 1px solid var(--border-hairline);
    min-height: 78px;
  }

  .np-track-meta {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .np-title {
    font-weight: 600;
    color: var(--text-primary);
    font-size: 14px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .np-idle {
    color: var(--text-secondary);
  }

  .np-sub {
    font-size: 12px;
    color: var(--text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .np-sep {
    margin: 0 5px;
    color: var(--text-muted);
  }

  .np-signal-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .np-signal-chain {
    font-family: var(--font-mono);
    font-size: 11.5px;
    color: var(--accent-gold);
  }

  .np-warn-wrap {
    position: relative;
  }

  .np-spec-warn-btn {
    background: var(--badge-warn-bg);
    color: var(--badge-warn-fg);
    border: 1px solid rgba(251, 191, 36, 0.5);
    border-radius: 3px;
    font-family: var(--font-mono);
    font-size: 11px;
    padding: 1px 6px;
    cursor: pointer;
  }

  .np-warn-popover {
    position: absolute;
    bottom: calc(100% + 6px);
    left: 0;
    width: 280px;
    background: var(--bg-surface);
    border: 1px solid var(--badge-warn-fg);
    border-radius: 4px;
    padding: 8px 10px;
    color: var(--badge-warn-fg);
    font-size: 11.5px;
    z-index: 50;
  }

  .np-transport {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
  }

  .np-buttons {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .np-btn {
    background: var(--bg-elevated);
    color: var(--text-primary);
    border: 1px solid var(--border-hairline);
    border-radius: 4px;
    padding: 4px 10px;
    cursor: pointer;
    font-size: 13px;
  }

  .np-btn-primary {
    background: var(--accent-gold);
    color: #0b0d11;
    border-color: var(--accent-gold);
    font-weight: 700;
    padding: 4px 14px;
  }

  .np-seek-row {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    max-width: 420px;
  }

  .np-time {
    font-family: var(--font-mono);
    font-size: 11.5px;
    color: var(--text-secondary);
    min-width: 40px;
  }

  .np-seek-slider {
    flex: 1;
    accent-color: var(--accent-gold);
  }

  .np-right {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 6px;
  }

  .np-vol-locked {
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--text-secondary);
  }

  .np-vol-slider-wrap {
    display: flex;
    align-items: center;
    gap: 8px;
    font-family: var(--font-mono);
    font-size: 11.5px;
    color: var(--text-primary);
  }
</style>
