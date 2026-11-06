<script lang="ts">
  import { LIBRARY_COPY_VI } from '../../api/copy/library-copy-vi'
  import { PLAYER_COPY_VI } from '../../api/copy/player-copy-vi'
  import { formatDurationMs, type TrackDto } from '../../api/types'
  import { playerStore } from '../../stores/player.svelte'
  import { playlistsStore } from '../../stores/playlists.svelte'
  import CoverImage from '../CoverImage.svelte'
  import Icon from '../ui/Icon.svelte'
  import InfoTip from '../ui/InfoTip.svelte'

  interface Props {
    track: TrackDto | undefined
    rowIndex: number
    startPx: number
    rowHeight: number
    onPlay: (track: TrackDto, rowIndex: number) => void
    onAddToPlaylist: (track: TrackDto) => void
  }

  let { track, rowIndex, startPx, rowHeight, onPlay, onAddToPlaylist }: Props = $props()
</script>

<div
  class="virtual-row"
  class:row-playing={track && playerStore.trackId === track.id}
  style={`transform: translateY(${startPx}px); height: ${rowHeight}px;`}
  role="row"
  aria-rowindex={rowIndex + 1}
>
  {#if track}
    <span class="col-no">{track.track_no ?? rowIndex + 1}</span>
    <span class="col-cover">
      <CoverImage
        coverId={track.cover_id}
        dominantColor={track.dominant_color}
        size="xs"
        px={28}
        rounded={3}
        alt={PLAYER_COPY_VI.coverAlt(track.album || track.title)}
      />
    </span>
    <span class="col-title" title={track.title}>
      {track.title}
      {#if track.spec_mismatch}
        <span class="spec-flag">
          <Icon name="warning" size={13} />
          <InfoTip label={LIBRARY_COPY_VI.specMismatch} text={LIBRARY_COPY_VI.specMismatchInfo} />
        </span>
      {/if}
      {#if track.missing}
        <span class="missing-flag">
          {LIBRARY_COPY_VI.missingFile}
          <InfoTip text={LIBRARY_COPY_VI.missingFileInfo} />
        </span>
      {/if}
    </span>
    <span class="col-artist" title={track.artist}>{track.artist || '—'}</span>
    <span class="col-album" title={track.album}>{track.album || '—'}</span>
    <span class="col-spec">{track.format_label}</span>
    <span class="col-dur">{formatDurationMs(track.duration_ms)}</span>
    <span class="col-act">
      <button
        type="button"
        class="row-btn"
        onclick={() => onPlay(track, rowIndex)}
        aria-label={LIBRARY_COPY_VI.playTrackAria(track.title)}
      >
        <Icon name="play" size={12} />
      </button>
      {#if playlistsStore.selectedPlaylistId !== null}
        <button
          type="button"
          class="row-btn"
          onclick={() => onAddToPlaylist(track)}
          aria-label={LIBRARY_COPY_VI.addToPlaylistAria(track.title)}
        >
          <Icon name="plus" size={13} />
        </button>
      {/if}
    </span>
  {:else}
    <span class="col-no">{rowIndex + 1}</span>
    <span class="col-cover"></span>
    <span class="col-title loading-cell">{LIBRARY_COPY_VI.loadingRow}</span>
  {/if}
</div>

<style>
  .virtual-row {
    display: grid;
    grid-template-columns: 44px 36px 1.6fr 1.1fr 1.1fr 195px 76px 86px;
    align-items: center;
    gap: 10px;
    padding: 0 16px;
    box-sizing: border-box;
    position: absolute;
    top: 0;
    left: 0;
    width: 100%;
    border-bottom: 1px solid rgba(38, 47, 63, 0.55);
    font-size: 13px;
    color: var(--text-primary);
  }

  .virtual-row:hover {
    background: var(--bg-elevated);
  }

  .row-playing {
    background: rgba(224, 159, 90, 0.14);
    color: var(--accent-gold);
  }

  .col-no,
  .col-spec,
  .col-dur {
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--text-secondary);
  }

  .col-cover {
    display: inline-flex;
    align-items: center;
  }

  .col-title,
  .col-artist,
  .col-album {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .spec-flag {
    display: inline-flex;
    align-items: center;
    color: var(--badge-warn-fg);
    margin-left: 4px;
  }

  .missing-flag {
    display: inline-flex;
    align-items: center;
    color: var(--badge-err-fg);
    font-size: 11px;
    margin-left: 4px;
  }

  .col-act {
    display: flex;
    gap: 4px;
  }

  .row-btn {
    background: var(--bg-surface);
    color: var(--text-primary);
    border: 1px solid var(--border-hairline);
    border-radius: 3px;
    padding: 2px 7px;
    font-size: 11px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
  }

  @media (max-width: 1000px) {
    .virtual-row {
      grid-template-columns: 36px 1.6fr 1fr 130px 56px 56px;
    }
    .virtual-row > .col-cover,
    .virtual-row > .col-album {
      display: none;
    }
  }
</style>
