<script lang="ts">
  import { COMMON_COPY_VI } from '../api/copy/common-copy-vi'
  import { LIBRARY_COPY_VI } from '../api/copy/library-copy-vi'
  import type { AlbumDto } from '../api/types'
  import CoverImage from './CoverImage.svelte'
  import Icon from './ui/Icon.svelte'

  interface Props {
    album: AlbumDto
    onOpen: (album: AlbumDto) => void
    onPlay: (album: AlbumDto) => void
  }

  let { album, onOpen, onPlay }: Props = $props()

  const albumTitle = $derived(album.album || COMMON_COPY_VI.untitledAlbum)
  const artistName = $derived(album.album_artist || COMMON_COPY_VI.unknownArtist)

  function handleCardKeydown(e: KeyboardEvent): void {
    if (e.key === 'Enter') {
      e.preventDefault()
      e.stopPropagation()
      onOpen(album)
    } else if (e.code === 'Space' || e.key === ' ') {
      e.preventDefault()
      e.stopPropagation()
      onPlay(album)
    }
  }

  function handlePlayClick(e: MouseEvent): void {
    e.stopPropagation()
    onPlay(album)
  }
</script>

<div
  class="album-card"
  role="button"
  tabindex="0"
  aria-label={LIBRARY_COPY_VI.albumCardAria(albumTitle, artistName, album.track_count)}
  onclick={() => onOpen(album)}
  onkeydown={handleCardKeydown}
>
  <div class="album-cover-wrap">
    <CoverImage
      coverId={album.cover_id}
      dominantColor={album.dominant_color}
      size="s"
      px={164}
      rounded={4}
      alt={LIBRARY_COPY_VI.coverAlt(albumTitle)}
    />
    <button
      type="button"
      class="album-play-overlay"
      tabindex="-1"
      aria-label={LIBRARY_COPY_VI.playAlbumAria(albumTitle)}
      onclick={handlePlayClick}
    >
      <Icon name="play" size={18} />
    </button>
  </div>

  <div class="album-info">
    <div class="album-name" title={albumTitle}>{albumTitle}</div>
    <div class="album-artist" title={artistName}>{artistName}</div>
    <div class="album-meta">
      <span>{LIBRARY_COPY_VI.trackCount(album.track_count)}</span>
      {#if album.year}
        <span>• {album.year}</span>
      {/if}
    </div>
  </div>
</div>

<style>
  .album-card {
    background: var(--bg-surface);
    border: 1px solid var(--border-hairline);
    border-radius: 6px;
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    cursor: pointer;
    user-select: none;
    transition:
      border-color 120ms ease,
      background-color 120ms ease;
  }

  .album-card:hover {
    background: var(--bg-elevated);
    border-color: rgba(224, 159, 90, 0.45);
  }

  .album-card:focus-visible {
    outline: 2px solid var(--accent-gold);
    outline-offset: 2px;
    background: var(--bg-elevated);
  }

  .album-cover-wrap {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 164px;
    height: 164px;
    margin: 0 auto;
  }

  .album-play-overlay {
    position: absolute;
    right: 8px;
    bottom: 8px;
    width: 38px;
    height: 38px;
    border-radius: 50%;
    border: 1px solid var(--accent-gold);
    background: var(--accent-gold);
    color: #0b0d11;
    font-size: 15px;
    font-weight: 700;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    opacity: 0;
    box-shadow: 0 4px 12px rgba(0, 0, 0, 0.65);
    transition: opacity 120ms ease;
  }

  .album-card:hover .album-play-overlay,
  .album-card:focus-visible .album-play-overlay,
  .album-card:focus-within .album-play-overlay {
    opacity: 1;
  }

  .album-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .album-name {
    font-weight: 600;
    color: var(--text-primary);
    font-size: 13.5px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .album-artist {
    font-size: 12px;
    color: var(--text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .album-meta {
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--text-muted);
    margin-top: 2px;
    font-variant-numeric: tabular-nums;
  }
</style>
