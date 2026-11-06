<script lang="ts">
  import { COMMON_COPY_VI } from '../api/copy/common-copy-vi'
  import { LIBRARY_COPY_VI } from '../api/copy/library-copy-vi'
  import { PLAYER_COPY_VI } from '../api/copy/player-copy-vi'
  import { formatDurationMs, formatSignalChain } from '../api/types'
  import { libraryStore } from '../stores/library.svelte'
  import { playerStore } from '../stores/player.svelte'
  import { uiPrefsStore } from '../stores/ui-prefs.svelte'
  import BitPerfectBadge from './BitPerfectBadge.svelte'
  import CoverImage from './CoverImage.svelte'
  import Icon from './ui/Icon.svelte'
  import InfoTip from './ui/InfoTip.svelte'

  const track = $derived(playerStore.track)
  const displayedPosMs = $derived(playerStore.isHidden ? 0 : playerStore.positionMs)

  const hasSpecWarning = $derived(playerStore.specWarnings.length > 0 || Boolean(track?.spec_mismatch))
  const warningMessages = $derived(
    playerStore.specWarnings.length > 0
      ? playerStore.specWarnings
      : track?.spec_mismatch ? [LIBRARY_COPY_VI.specMismatchInfo] : [],
  )

  function handleSeekChange(e: Event): void {
    const target = e.currentTarget as HTMLInputElement
    void playerStore.seek(Number(target.value))
  }

  function openCoverMode(): void {
    uiPrefsStore.setNowPlayingMode('cover')
    libraryStore.openNowPlaying()
  }

  function handleVolumeInput(e: Event): void {
    const target = e.currentTarget as HTMLInputElement
    void playerStore.setVolume(Number(target.value))
  }
</script>

<footer class="now-playing-bar" aria-label={PLAYER_COPY_VI.barAria}>
  <div class="np-left">
    <button
      type="button"
      class="np-open-btn"
      onclick={() => libraryStore.openNowPlaying()}
      aria-label={PLAYER_COPY_VI.openNowPlaying}
    >
      <CoverImage
        coverId={track?.cover_id}
        dominantColor={track?.dominant_color}
        size="xs"
        px={48}
        rounded={4}
        alt={track ? PLAYER_COPY_VI.coverAlt(track.album || track.title) : PLAYER_COPY_VI.coverAltIdle}
      />
      <div class="np-track-meta">
        {#if track}
          <div class="np-title" title={track.title}>{track.title}</div>
          <div class="np-sub">
            <span>{track.artist || COMMON_COPY_VI.unknownArtist}</span>
            <span class="np-sep">•</span>
            <span>{track.album || COMMON_COPY_VI.unknownAlbum}</span>
          </div>
        {:else}
          <div class="np-title np-idle">{PLAYER_COPY_VI.noTrack}</div>
          <div class="np-sub">{PLAYER_COPY_VI.noTrackHint}</div>
        {/if}
      </div>
    </button>

    <div class="np-signal-row">
      <span class="np-signal-chain">
        {formatSignalChain(playerStore.sourceLabel, playerStore.deviceLabel)}
      </span>
      {#if hasSpecWarning}
        <span class="np-spec-warn">
          <Icon name="warning" size={14} />
          {LIBRARY_COPY_VI.specMismatch}
          <InfoTip>
            {#each [LIBRARY_COPY_VI.specMismatchInfo, ...warningMessages.filter((m) => m !== LIBRARY_COPY_VI.specMismatchInfo)] as msg (msg)}
              <span class="np-warn-line">{msg}</span>
            {/each}
          </InfoTip>
        </span>
      {/if}
    </div>
  </div>

  <div class="np-transport">
    <div class="np-buttons">
      <button type="button" class="np-btn" onclick={() => void playerStore.previous()} aria-label={PLAYER_COPY_VI.prev}>
        <Icon name="prev" />
      </button>
      <button
        type="button"
        class="np-btn np-btn-primary"
        onclick={() => void playerStore.togglePlayPause()}
        aria-label={playerStore.state === 'playing' ? PLAYER_COPY_VI.pause : PLAYER_COPY_VI.play}
      >
        <Icon name={playerStore.state === 'playing' ? 'pause' : 'play'} size={18} />
      </button>
      <button type="button" class="np-btn" onclick={() => void playerStore.next()} aria-label={PLAYER_COPY_VI.next}>
        <Icon name="next" />
      </button>
      <button type="button" class="np-btn" onclick={() => void playerStore.stop()} aria-label={PLAYER_COPY_VI.stop}>
        <Icon name="stop" />
      </button>
    </div>

    <div class="np-seek-row">
      <span class="np-time">{formatDurationMs(displayedPosMs)}</span>
      <input
        type="range"
        class="np-seek-slider"
        min="0"
        max={Math.max(1, playerStore.durationMs)}
        value={displayedPosMs}
        onchange={handleSeekChange}
        aria-label={PLAYER_COPY_VI.seekAria}
      />
      <span class="np-time">{formatDurationMs(playerStore.durationMs)}</span>
    </div>
  </div>

  <div class="np-right">
    <div class="np-right-row">
      <button type="button" class="np-cover-btn" onclick={() => libraryStore.openNowPlaying()}>
        <Icon name="now-playing" size={14} />
        {PLAYER_COPY_VI.openNowPlaying}
      </button>
      <button type="button" class="np-cover-btn" onclick={openCoverMode} aria-label={PLAYER_COPY_VI.coverModeAria}>
        <Icon name="cover" size={14} />
      </button>
      <BitPerfectBadge status={playerStore.bitPerfect} />
    </div>
    <div class="np-volume">
      {#if !playerStore.volumeCaps.locked}
        <label class="np-vol-slider-wrap">
          <span>{playerStore.volumeDb.toFixed(1)} dB</span>
          <input
            type="range"
            min={playerStore.volumeCaps.min_db ?? -60}
            max={playerStore.volumeCaps.max_db ?? 0}
            step={playerStore.volumeCaps.step_db ?? 0.5}
            value={playerStore.volumeDb}
            oninput={handleVolumeInput}
            aria-label={PLAYER_COPY_VI.dacVolumeAria}
          />
        </label>
      {:else}
        <span class="np-vol-locked">
          {PLAYER_COPY_VI.volumeOnDac}
          <InfoTip text={PLAYER_COPY_VI.volumeOnDacInfo} />
        </span>
      {/if}
    </div>
  </div>
</footer>

<style>
  .now-playing-bar {
    display: grid;
    grid-template-columns: 1.25fr 1.35fr 1.05fr;
    align-items: center;
    gap: 16px;
    padding: 8px 18px;
    background: var(--bg-panel);
    border-top: 1px solid var(--border-hairline);
    min-height: 78px;
  }
  .np-left { min-width: 0; display: flex; flex-direction: column; gap: 4px; }
  .np-open-btn {
    display: flex; align-items: center; gap: 10px; background: transparent;
    border: 1px solid transparent; border-radius: 5px; padding: 3px 6px 3px 3px;
    color: inherit; cursor: pointer; text-align: left; min-width: 0;
  }
  .np-open-btn:hover { background: var(--bg-surface); border-color: var(--border-hairline); }
  .np-open-btn:focus-visible { outline: 2px solid var(--accent-gold); outline-offset: 2px; }
  .np-track-meta { min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .np-title { font-weight: 600; color: var(--text-primary); font-size: 13.5px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .np-idle, .np-sub { font-size: 12px; color: var(--text-secondary); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .np-sep { margin: 0 5px; color: var(--text-muted); }
  .np-signal-row { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; padding-left: 4px; }
  .np-signal-chain { font-family: var(--font-mono); font-size: 11px; color: var(--accent-gold); }
  .np-spec-warn {
    display: inline-flex; align-items: center; gap: 4px;
    color: var(--badge-warn-fg); font-size: 11px;
  }
  .np-warn-line { display: block; }
  .np-warn-line + .np-warn-line { margin-top: 4px; }
  .np-transport { display: flex; flex-direction: column; align-items: center; gap: 6px; }
  .np-buttons { display: flex; align-items: center; gap: 8px; }
  .np-btn { display: inline-flex; align-items: center; justify-content: center; background: var(--bg-elevated); color: var(--text-primary); border: 1px solid var(--border-hairline); border-radius: 4px; padding: 5px 10px; cursor: pointer; font-size: 13px; }
  .np-btn-primary { background: var(--accent-gold); color: #0b0d11; border-color: var(--accent-gold); font-weight: 700; padding: 4px 14px; }
  .np-seek-row { display: flex; align-items: center; gap: 8px; width: 100%; max-width: 420px; }
  .np-time { font-family: var(--font-mono); font-size: 11.5px; color: var(--text-secondary); min-width: 40px; font-variant-numeric: tabular-nums; }
  .np-seek-slider { flex: 1; accent-color: var(--accent-gold); }
  .np-right { display: flex; flex-direction: column; align-items: flex-end; gap: 6px; }
  .np-right-row { display: flex; align-items: center; gap: 8px; }
  .np-cover-btn {
    background: var(--bg-surface); color: var(--text-secondary); border: 1px solid var(--border-hairline);
    display: inline-flex; align-items: center; gap: 5px; white-space: nowrap;
    border-radius: 3px; padding: 3px 9px; font-size: 11.5px; cursor: pointer;
  }
  .np-cover-btn:hover { color: var(--text-primary); }
  .np-cover-btn:focus-visible { outline: 2px solid var(--accent-gold); outline-offset: 2px; }
  .np-vol-locked { display: inline-flex; align-items: center; gap: 2px; font-size: 11.5px; color: var(--text-secondary); }
  .np-vol-slider-wrap { display: flex; align-items: center; gap: 8px; font-family: var(--font-mono); font-size: 11.5px; color: var(--text-primary); }
</style>
