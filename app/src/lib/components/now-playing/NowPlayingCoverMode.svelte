<script lang="ts">
  import { onMount } from 'svelte'
  import { COMMON_COPY_VI } from '../../api/copy/common-copy-vi'
  import { PLAYER_COPY_VI } from '../../api/copy/player-copy-vi'
  import { coverUrl, sanitizeDominantColor } from '../../api/cover-url'
  import { formatDurationMs } from '../../api/types'
  import { libraryStore } from '../../stores/library.svelte'
  import { playerStore } from '../../stores/player.svelte'
  import { uiPrefsStore } from '../../stores/ui-prefs.svelte'
  import BitPerfectBadge from '../BitPerfectBadge.svelte'
  import CoverImage from '../CoverImage.svelte'
  import Icon from '../ui/Icon.svelte'

  let frameEl = $state<HTMLElement | null>(null)
  let failedBackdropUrl = $state<string | null>(null)

  const track = $derived(playerStore.track)
  const title = $derived(track?.title || PLAYER_COPY_VI.noTrack)
  const artist = $derived(track?.artist || COMMON_COPY_VI.unknownArtist)
  const album = $derived(track?.album || COMMON_COPY_VI.unknownAlbum)
  const tint = $derived(sanitizeDominantColor(track?.dominant_color) ?? '#181d27')
  const backdropUrl = $derived(coverUrl(track?.cover_id, 's'))
  const showBackdrop = $derived(backdropUrl !== null && failedBackdropUrl !== backdropUrl)
  const displayedPosMs = $derived(playerStore.isHidden ? 0 : playerStore.positionMs)

  function handleSeekChange(e: Event): void {
    const target = e.currentTarget as HTMLInputElement
    void playerStore.seek(Number(target.value))
  }

  onMount(() => {
    frameEl?.focus()
  })
</script>

<section
  class="cover-mode"
  bind:this={frameEl}
  tabindex="-1"
  style={`--cover-tint: ${tint};`}
  aria-label={PLAYER_COPY_VI.coverModeViewAria}
>
  {#if showBackdrop && backdropUrl}
    <img
      class="cover-backdrop"
      src={backdropUrl}
      alt=""
      aria-hidden="true"
      decoding="async"
      onerror={() => {
        failedBackdropUrl = backdropUrl
      }}
    />
  {/if}
  <div class="cover-tint" aria-hidden="true"></div>
  <div class="cover-scrim" aria-hidden="true"></div>

  <header class="cover-top">
    <button type="button" class="cover-btn" aria-keyshortcuts="Escape" onclick={() => libraryStore.closeNowPlaying()}>
      <Icon name="chevron" size={14} />
      {COMMON_COPY_VI.back}
    </button>
    <button
      type="button"
      class="cover-btn"
      onclick={() => uiPrefsStore.setNowPlayingMode('console')}
      aria-label={PLAYER_COPY_VI.consoleModeAria}
      aria-keyshortcuts="C"
    >
      <Icon name="now-playing" size={14} />
    </button>
  </header>

  <div class="cover-center">
    <div class="cover-art">
      <CoverImage
        coverId={track?.cover_id}
        dominantColor={track?.dominant_color}
        size="l"
        fluid
        rounded={10}
        alt={track ? PLAYER_COPY_VI.coverAlt(track.album || track.title) : PLAYER_COPY_VI.coverAltIdle}
      />
    </div>

    <div class="cover-meta">
      <h1 class="cover-title" title={title}>{title}</h1>
      <div class="cover-artist">{artist}</div>
      <div class="cover-album">{album}{#if track?.year}<span> • {track.year}</span>{/if}</div>
    </div>

    <div class="cover-seek">
      <span class="cover-time">{formatDurationMs(displayedPosMs)}</span>
      <input
        type="range"
        class="cover-slider"
        min="0"
        max={Math.max(1, playerStore.durationMs)}
        value={displayedPosMs}
        onchange={handleSeekChange}
        aria-label={PLAYER_COPY_VI.seekAria}
      />
      <span class="cover-time">{formatDurationMs(playerStore.durationMs)}</span>
    </div>

    <div class="cover-transport">
      <button type="button" class="cover-ctrl" onclick={() => void playerStore.previous()} aria-label={PLAYER_COPY_VI.prev}>
        <Icon name="prev" size={18} />
      </button>
      <button
        type="button"
        class="cover-ctrl cover-ctrl-primary"
        onclick={() => void playerStore.togglePlayPause()}
        aria-label={playerStore.state === 'playing' ? PLAYER_COPY_VI.pause : PLAYER_COPY_VI.play}
      >
        <Icon name={playerStore.state === 'playing' ? 'pause' : 'play'} size={22} />
      </button>
      <button type="button" class="cover-ctrl" onclick={() => void playerStore.next()} aria-label={PLAYER_COPY_VI.next}>
        <Icon name="next" size={18} />
      </button>
    </div>

    <div class="cover-badge">
      <BitPerfectBadge status={playerStore.bitPerfect} placement="up" />
    </div>
  </div>
</section>

<style>
  .cover-mode {
    position: relative;
    width: 100%;
    flex: 1 1 auto;
    min-height: 0;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    color: var(--text-primary);
    background: linear-gradient(155deg, var(--cover-tint) 0%, var(--bg-chassis) 78%);
    outline: none;
    animation: cover-fade-in 180ms ease-out;
  }
  .cover-backdrop {
    position: absolute;
    inset: -8%;
    width: 116%;
    height: 116%;
    object-fit: cover;
    filter: blur(48px) saturate(1.15);
    pointer-events: none;
  }
  .cover-tint {
    position: absolute;
    inset: 0;
    background: var(--cover-tint);
    opacity: 0.5;
    pointer-events: none;
  }
  .cover-scrim {
    position: absolute;
    inset: 0;
    background: linear-gradient(180deg, rgba(11, 13, 17, 0.45) 0%, rgba(11, 13, 17, 0.78) 100%);
    pointer-events: none;
  }
  .cover-top {
    position: relative;
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 14px 20px;
  }
  .cover-center {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 14px;
    padding: 0 24px 28px;
  }
  .cover-art {
    width: min(52vh, 62vw, 640px);
    box-shadow: 0 18px 48px rgba(0, 0, 0, 0.55);
    border-radius: 10px;
  }
  .cover-meta {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    max-width: min(90vw, 760px);
    text-align: center;
  }
  .cover-title {
    margin: 0;
    font-family: var(--font-display);
    font-size: clamp(20px, 3.4vmin, 34px);
    color: var(--text-primary);
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .cover-artist { font-size: clamp(14px, 2.2vmin, 19px); font-weight: 600; color: var(--text-primary); }
  .cover-album { font-size: 13px; color: var(--text-secondary); }
  .cover-seek {
    display: flex;
    align-items: center;
    gap: 10px;
    width: min(80vw, 560px);
  }
  .cover-time {
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--text-primary);
    min-width: 44px;
    font-variant-numeric: tabular-nums;
  }
  .cover-slider { flex: 1; accent-color: var(--accent-gold); }
  .cover-transport { display: flex; align-items: center; gap: 12px; }
  .cover-btn, .cover-ctrl {
    background: rgba(11, 13, 17, 0.55);
    color: var(--text-primary);
    border: 1px solid rgba(238, 241, 246, 0.22);
    border-radius: 4px;
    padding: 6px 12px;
    font-size: 12.5px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
  }
  .cover-ctrl { font-size: 16px; min-width: 44px; padding: 8px 14px; }
  .cover-ctrl-primary { background: var(--accent-gold); color: #0b0d11; border-color: var(--accent-gold); font-weight: 700; }
  .cover-btn:focus-visible, .cover-ctrl:focus-visible { outline: 2px solid var(--accent-gold); outline-offset: 2px; }
  .cover-badge { transform: scale(0.9); }
  @keyframes cover-fade-in {
    from { opacity: 0; }
    to { opacity: 1; }
  }
  @media (prefers-reduced-motion: reduce) {
    .cover-mode { animation: none; }
  }
</style>
