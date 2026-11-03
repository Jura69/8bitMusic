<script lang="ts">
  import { formatDurationMs, type TrackDto } from '../../api/types'
  import { playerStore } from '../../stores/player.svelte'
  import { playlistsStore } from '../../stores/playlists.svelte'
  import CoverImage from '../CoverImage.svelte'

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
        alt={`Ảnh bìa ${track.album || track.title}`}
      />
    </span>
    <span class="col-title" title={track.title}>
      {track.title}
      {#if track.spec_mismatch}
        <span class="spec-flag" title="Header khai báo sai lệch với luồng âm thanh thực">
          ⚠
        </span>
      {/if}
      {#if track.missing}
        <span class="missing-flag" title="Không tìm thấy tệp trên ổ đĩa">[Mất file]</span>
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
        aria-label={`Phát ${track.title}`}
      >
        ▶
      </button>
      {#if playlistsStore.selectedPlaylistId !== null}
        <button
          type="button"
          class="row-btn"
          onclick={() => onAddToPlaylist(track)}
          title="Thêm vào playlist đang chọn"
          aria-label={`Thêm ${track.title} vào playlist`}
        >
          +PL
        </button>
      {/if}
    </span>
  {:else}
    <span class="col-no">{rowIndex + 1}</span>
    <span class="col-cover"></span>
    <span class="col-title loading-cell">Đang tải trang dữ liệu...</span>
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
    color: var(--badge-warn-fg);
    margin-left: 4px;
  }

  .missing-flag {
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
  }
</style>
