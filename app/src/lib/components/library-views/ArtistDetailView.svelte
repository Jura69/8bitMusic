<script lang="ts">
  import { albumsOfArtist } from '../../api/album-sort-filter'
  import { COMMON_COPY_VI } from '../../api/copy/common-copy-vi'
  import { LIBRARY_COPY_VI as COPY } from '../../api/copy/library-copy-vi'
  import { formatDurationMs, type AlbumDto } from '../../api/types'
  import { fetchAllAlbumTracks, libraryStore } from '../../stores/library.svelte'
  import { playerStore } from '../../stores/player.svelte'
  import AlbumCard from '../AlbumCard.svelte'
  import CoverImage from '../CoverImage.svelte'
  import Icon from '../ui/Icon.svelte'
  import InfoTip from '../ui/InfoTip.svelte'

  const artistName = $derived(libraryStore.selectedArtist ?? '')
  const displayName = $derived(artistName || COMMON_COPY_VI.unknownArtist)
  const summary = $derived(libraryStore.artists.find((a) => a.artist === artistName) ?? null)
  const albums = $derived(albumsOfArtist(libraryStore.albums, artistName))
  const appearsOn = $derived(libraryStore.artistAppearsOn)

  async function playAlbum(album: AlbumDto): Promise<void> {
    const tracks = await fetchAllAlbumTracks(album)
    await playerStore.loadAndPlay(tracks.map((t) => t.id), 0)
  }

  function playAppearsOn(index: number): void {
    void playerStore.loadAndPlay(appearsOn.map((t) => t.id), index)
  }
</script>

<section class="artist-detail" aria-label={displayName}>
  <button type="button" class="btn-back" aria-keyshortcuts="Escape" onclick={() => libraryStore.closeArtistDetail()}>
    <Icon name="chevron" size={14} />
    {COMMON_COPY_VI.back}
  </button>

  <header class="hero">
    <span class="hero-cover">
      <CoverImage
        coverId={summary?.cover_id}
        dominantColor={summary?.dominant_color}
        size="s"
        px={150}
        rounded={75}
        alt={displayName}
      />
    </span>
    <div class="hero-meta">
      <span class="eyebrow">{COPY.artistEyebrow}</span>
      <h1>{displayName}</h1>
      {#if summary}
        <span class="sub">{COPY.artistSummary(summary.album_count, summary.track_count)}</span>
      {/if}
    </div>
  </header>

  <h2 class="section-title">{COPY.artistAlbumsHeading}</h2>
  <div class="album-grid">
    {#each albums as album (`${album.album_artist}::${album.album}`)}
      <AlbumCard {album} onOpen={(a) => void libraryStore.openAlbumDetail(a)} onPlay={(a) => void playAlbum(a)} />
    {/each}
  </div>

  {#if appearsOn.length > 0}
    <h2 class="section-title">
      {COPY.appearsOn}
      <InfoTip text={COPY.appearsOnInfo} />
    </h2>
    <ul class="appears-list">
      {#each appearsOn as track, idx (track.id)}
        <li class="appears-row">
          <button
            type="button"
            class="row-btn"
            aria-label={COPY.playTrackAria(track.title)}
            onclick={() => playAppearsOn(idx)}
          >
            <Icon name="play" size={12} />
          </button>
          <span class="appears-title">{track.title}</span>
          <span class="appears-sub">{track.album || COMMON_COPY_VI.unknownAlbum} · {track.album_artist}</span>
          <span class="appears-dur">{formatDurationMs(track.duration_ms)}</span>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  .artist-detail {
    padding: 16px 20px;
    overflow-y: auto;
    height: 100%;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .btn-back {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    width: fit-content;
    padding: 5px 12px;
    border-radius: 4px;
    border: 1px solid var(--border-hairline);
    background: var(--bg-surface);
    color: var(--text-primary);
    font-size: 12.5px;
    cursor: pointer;
  }
  .hero {
    display: flex;
    align-items: center;
    gap: 20px;
  }
  .hero-cover {
    width: 150px;
    height: 150px;
    border-radius: 50%;
    overflow: hidden;
    flex-shrink: 0;
  }
  .hero-meta {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .eyebrow {
    font-size: 12px;
    color: var(--accent-gold);
  }
  .hero-meta h1 {
    margin: 0;
    font-family: var(--font-display);
    font-size: 26px;
  }
  .sub {
    font-size: 13px;
    color: var(--text-secondary);
  }
  .section-title {
    display: flex;
    align-items: center;
    gap: 4px;
    margin: 6px 0 0;
    font-family: var(--font-display);
    font-size: 16px;
    color: var(--text-primary);
  }
  .album-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
    gap: 16px;
  }
  .appears-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .appears-row {
    display: grid;
    grid-template-columns: auto 1.2fr 1fr auto;
    align-items: center;
    gap: 10px;
    padding: 6px 8px;
    border-radius: 4px;
    font-size: 13px;
  }
  .appears-row:hover {
    background: var(--bg-surface);
  }
  .appears-title,
  .appears-sub {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .appears-sub {
    color: var(--text-secondary);
  }
  .appears-dur {
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--text-muted);
  }
  .row-btn {
    display: inline-flex;
    padding: 3px 7px;
    border-radius: 3px;
    border: 1px solid var(--border-hairline);
    background: var(--bg-surface);
    color: var(--text-primary);
    cursor: pointer;
  }
</style>
