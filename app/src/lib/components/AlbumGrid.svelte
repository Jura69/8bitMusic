<script lang="ts">
  import type { AlbumDto, ArtistDto } from '../api/types'
  import { fetchAllAlbumTracks, libraryStore } from '../stores/library.svelte'
  import { playerStore } from '../stores/player.svelte'
  import AlbumCard from './AlbumCard.svelte'

  interface Props {
    mode?: 'albums' | 'artists'
  }

  let { mode = 'albums' }: Props = $props()

  async function playEntireAlbum(album: AlbumDto): Promise<void> {
    const tracks = await fetchAllAlbumTracks(album)
    const ids = tracks.map((t) => t.id)
    await playerStore.loadAndPlay(ids, 0)
  }

  function openAlbumDetail(album: AlbumDto): void {
    void libraryStore.openAlbumDetail(album)
  }

  function openArtistTracks(artist: ArtistDto): void {
    void libraryStore.setFilter({
      artist: artist.artist,
    })
  }
</script>

<section
  class="catalog-grid-view"
  aria-label={mode === 'albums' ? 'Lưới Album' : 'Danh sách Nghệ sĩ'}
>
  {#if mode === 'albums'}
    <header class="section-header">
      <h2>ALBUM ({libraryStore.albums.length})</h2>
    </header>
    {#if libraryStore.albums.length === 0}
      <p class="empty-msg">Chưa có album nào trong thư viện.</p>
    {:else}
      <div class="album-grid">
        {#each libraryStore.albums as album (`${album.album_artist}::${album.album}`)}
          <AlbumCard {album} onOpen={openAlbumDetail} onPlay={playEntireAlbum} />
        {/each}
      </div>
    {/if}
  {:else}
    <header class="section-header">
      <h2>NGHỆ SĨ ({libraryStore.artists.length})</h2>
    </header>
    {#if libraryStore.artists.length === 0}
      <p class="empty-msg">Chưa có nghệ sĩ nào trong thư viện.</p>
    {:else}
      <div class="artist-list">
        {#each libraryStore.artists as artist (artist.artist)}
          <button
            type="button"
            class="artist-row"
            onclick={() => openArtistTracks(artist)}
          >
            <span class="artist-name">{artist.artist || 'Nghệ sĩ chưa rõ'}</span>
            <span class="artist-stats">
              {artist.album_count} album • {artist.track_count} bài hát
            </span>
          </button>
        {/each}
      </div>
    {/if}
  {/if}
</section>

<style>
  .catalog-grid-view {
    padding: 16px 20px;
    overflow-y: auto;
    height: 100%;
    box-sizing: border-box;
  }

  .section-header h2 {
    font-family: var(--font-display);
    font-size: 14px;
    letter-spacing: 0.06em;
    color: var(--text-secondary);
    margin: 0 0 14px;
  }

  .album-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(192px, 1fr));
    gap: 14px;
  }

  .artist-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .artist-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 10px 14px;
    background: var(--bg-surface);
    border: 1px solid var(--border-hairline);
    border-radius: 4px;
    color: var(--text-primary);
    cursor: pointer;
    text-align: left;
    transition: background-color 120ms ease;
  }

  .artist-row:hover {
    background: var(--bg-elevated);
  }

  .artist-row:focus-visible {
    outline: 2px solid var(--accent-gold);
    outline-offset: 2px;
  }

  .artist-stats {
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--text-secondary);
    font-variant-numeric: tabular-nums;
  }

  .empty-msg {
    color: var(--text-secondary);
    font-size: 13px;
  }
</style>
