<script lang="ts">
  import { COMMON_COPY_VI } from '../api/copy/common-copy-vi'
  import { ENDPOINT_VOLUME_COPY_VI } from '../api/copy/endpoint-volume-copy-vi'
  import { LIBRARY_COPY_VI } from '../api/copy/library-copy-vi'
  import { PLAYER_COPY_VI } from '../api/copy/player-copy-vi'
  import { sanitizeDominantColor } from '../api/cover-url'
  import { formatDurationMs } from '../api/types'
  import { endpointVolumeStore } from '../stores/endpoint-volume.svelte'
  import { libraryStore } from '../stores/library.svelte'
  import { playerStore } from '../stores/player.svelte'
  import { uiPrefsStore } from '../stores/ui-prefs.svelte'
  import BitPerfectBadge from './BitPerfectBadge.svelte'
  import CoverImage from './CoverImage.svelte'
  import SignalPathDiagram from './SignalPathDiagram.svelte'
  import Icon from './ui/Icon.svelte'
  import InfoTip from './ui/InfoTip.svelte'

  const track = $derived(playerStore.track)
  const title = $derived(track?.title || PLAYER_COPY_VI.noTrack)
  const artist = $derived(track?.artist || COMMON_COPY_VI.unknownArtist)
  const album = $derived(track?.album || COMMON_COPY_VI.unknownAlbum)
  const bgTint = $derived(sanitizeDominantColor(track?.dominant_color) ?? '#181d27')
  const stageGradient = $derived(`linear-gradient(155deg, ${bgTint} 0%, var(--bg-chassis) 72%)`)
  const displayedPosMs = $derived(playerStore.isHidden ? 0 : playerStore.positionMs)

  function handleSeekChange(e: Event): void {
    const target = e.currentTarget as HTMLInputElement
    void playerStore.seek(Number(target.value))
  }

  function handleVolumeInput(e: Event): void {
    const target = e.currentTarget as HTMLInputElement
    void playerStore.setVolume(Number(target.value))
  }
</script>

<section
  class="now-playing-stage"
  style={`background: ${stageGradient};`}
  aria-label={PLAYER_COPY_VI.nowPlayingAria}
>
  <header class="npv-top">
    <button type="button" class="btn-back" aria-keyshortcuts="Escape" onclick={() => libraryStore.closeNowPlaying()}>
      <Icon name="chevron" size={14} />
      {COMMON_COPY_VI.back}
    </button>
    <div class="npv-badge-row">
      <button
        type="button"
        class="btn-back"
        onclick={() => uiPrefsStore.setNowPlayingMode('cover')}
        aria-label={PLAYER_COPY_VI.coverModeAria}
        aria-keyshortcuts="C"
      >
        <Icon name="cover" size={14} />
      </button>
      <BitPerfectBadge status={playerStore.bitPerfect} placement="down" />
    </div>
  </header>

  <div class="npv-hero">
    <div class="npv-cover">
      <CoverImage
        coverId={track?.cover_id}
        dominantColor={track?.dominant_color}
        size="l"
        fluid
        rounded={8}
        alt={track ? PLAYER_COPY_VI.coverAlt(track.album || track.title) : PLAYER_COPY_VI.coverAltIdle}
      />
    </div>

    <div class="npv-meta">
      <span class="npv-eyebrow">{PLAYER_COPY_VI.nowPlayingEyebrow}</span>
      <h2 class="npv-title" title={title}>{title}</h2>
      <div class="npv-artist">{artist}</div>
      <div class="npv-album">
        <span>{album}</span>
        {#if track?.year}<span>• {track.year}</span>{/if}
        {#if playerStore.sourceLabel}
          <span>•</span>
          <span class="npv-spec-pill">{playerStore.sourceLabel}</span>
        {/if}
      </div>

      {#if playerStore.specWarnings.length > 0 || track?.spec_mismatch}
        <div class="npv-warn-box" role="note">
          <Icon name="warning" size={14} />
          {LIBRARY_COPY_VI.specMismatch}
          <InfoTip>
            <span class="npv-warn-line">{LIBRARY_COPY_VI.specMismatchInfo}</span>
            {#each playerStore.specWarnings as warning (warning)}
              <span class="npv-warn-line">{warning}</span>
            {/each}
          </InfoTip>
        </div>
      {/if}

      <div class="npv-seek">
        <span class="npv-time">{formatDurationMs(displayedPosMs)}</span>
        <input
          type="range"
          class="npv-slider"
          min="0"
          max={Math.max(1, playerStore.durationMs)}
          value={displayedPosMs}
          onchange={handleSeekChange}
          aria-label={PLAYER_COPY_VI.seekAria}
        />
        <span class="npv-time">{formatDurationMs(playerStore.durationMs)}</span>
      </div>

      <div class="npv-controls">
        <div class="npv-btns">
          <button
            type="button"
            class="ctrl-btn"
            onclick={() => void playerStore.previous()}
            aria-label={PLAYER_COPY_VI.prev}
          >
            <Icon name="prev" />
          </button>
          <button
            type="button"
            class="ctrl-btn ctrl-primary"
            onclick={() => void playerStore.togglePlayPause()}
            aria-label={playerStore.state === 'playing' ? PLAYER_COPY_VI.pause : PLAYER_COPY_VI.play}
          >
            <Icon name={playerStore.state === 'playing' ? 'pause' : 'play'} />
            {playerStore.state === 'playing' ? PLAYER_COPY_VI.pause : PLAYER_COPY_VI.play}
          </button>
          <button
            type="button"
            class="ctrl-btn"
            onclick={() => void playerStore.next()}
            aria-label={PLAYER_COPY_VI.next}
          >
            <Icon name="next" />
          </button>
          <button
            type="button"
            class="ctrl-btn"
            onclick={() => void playerStore.stop()}
            aria-label={PLAYER_COPY_VI.stop}
          >
            <Icon name="stop" />
          </button>
        </div>

        <div class="npv-vol">
          {#if !playerStore.volumeCaps.locked && !endpointVolumeStore.isLocked}
            <label class="vol-wrap">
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
            <span class="vol-locked">
              {endpointVolumeStore.isLocked && endpointVolumeStore.status.integrity === 'untouched'
                ? ENDPOINT_VOLUME_COPY_VI.lockedHint
                : (endpointVolumeStore.windowsVolumeLabel ?? PLAYER_COPY_VI.volumeOnDac)}
              <InfoTip text={PLAYER_COPY_VI.volumeOnDacInfo} />
            </span>
          {/if}
        </div>
      </div>
    </div>
  </div>

  <SignalPathDiagram />
</section>

<style>
  .now-playing-stage {
    height: 100%;
    overflow-y: auto;
    padding: 16px 24px 24px;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }
  .npv-top { display: flex; justify-content: space-between; align-items: center; gap: 12px; }
  .btn-back, .ctrl-btn {
    background: var(--bg-surface);
    color: var(--text-primary);
    border: 1px solid var(--border-hairline);
    border-radius: 4px;
    padding: 6px 12px;
    font-size: 12.5px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .btn-back:focus-visible, .ctrl-btn:focus-visible { outline: 2px solid var(--accent-gold); outline-offset: 2px; }
  .npv-hero { display: flex; align-items: center; gap: 26px; flex-wrap: wrap; }
  .npv-cover { width: clamp(180px, 30vw, 440px); flex-shrink: 0; }
  .npv-badge-row { display: flex; align-items: center; gap: 10px; }
  .npv-meta { flex: 1; min-width: 260px; display: flex; flex-direction: column; gap: 6px; }
  .npv-eyebrow { font-size: 12px; color: var(--accent-gold); }
  .npv-title { font-family: var(--font-display); font-size: 26px; margin: 0; color: var(--text-primary); }
  .npv-artist { font-size: 15px; font-weight: 600; color: var(--text-secondary); }
  .npv-album {
    display: flex; align-items: center; gap: 8px; flex-wrap: wrap;
    font-size: 13px; color: var(--text-secondary);
  }
  .npv-spec-pill {
    font-family: var(--font-mono); font-size: 11.5px; color: var(--accent-gold);
    background: var(--bg-surface); border: 1px solid var(--border-hairline); padding: 2px 8px; border-radius: 3px;
  }
  .npv-warn-box {
    background: var(--badge-warn-bg); color: var(--badge-warn-fg);
    border: 1px solid rgba(251, 191, 36, 0.45); border-radius: 4px;
    padding: 5px 10px; font-size: 12px;
    display: inline-flex; align-items: center; gap: 6px; width: fit-content;
  }
  .npv-warn-line { display: block; }
  .npv-warn-line + .npv-warn-line { margin-top: 4px; }
  .npv-seek { display: flex; align-items: center; gap: 10px; margin-top: 6px; max-width: 560px; }
  .npv-time { font-family: var(--font-mono); font-size: 12px; color: var(--text-secondary); min-width: 44px; font-variant-numeric: tabular-nums; }
  .npv-slider { flex: 1; accent-color: var(--accent-gold); }
  .npv-controls { display: flex; align-items: center; justify-content: space-between; gap: 16px; flex-wrap: wrap; margin-top: 4px; }
  .npv-btns { display: flex; align-items: center; gap: 8px; }
  .ctrl-primary { background: var(--accent-gold); color: #0b0d11; border-color: var(--accent-gold); font-weight: 700; padding: 6px 16px; }
  .vol-wrap { font-family: var(--font-mono); font-size: 11.5px; color: var(--text-secondary); display: flex; align-items: center; gap: 8px; }
  .vol-locked { font-size: 12px; color: var(--text-secondary); display: flex; align-items: center; gap: 2px; }
</style>
