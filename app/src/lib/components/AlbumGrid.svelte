<script lang="ts">
  import { apiLibraryTracks } from '../api/commands'
  import type { AlbumDto, ArtistDto } from '../api/types'
  import { libraryStore } from '../stores/library.svelte'
  import { playerStore } from '../stores/player.svelte'

  interface Props {
    mode?: 'albums' | 'artists'
  }

  let { mode = 'albums' }: Props = $props()

  async function playEntireAlbum(album: AlbumDto): Promise<void> {
    const page = await apiLibraryTracks(
      { album_artist: album.album_artist, album: album.album },
      0,
      500,
    )
    const ids = page.items.map((t) => t.id)
    await playerStore.loadAndPlay(ids, 0)
  }

  function openAlbumTracks(album: AlbumDto): void {
    void libraryStore.setFilter({
      album_artist: album.album_artist,
      album: album.album,
    })
  }

  function openArtistTracks(artist: ArtistDto): void {
    void libraryStore.setFilter({
      artist: artist.artist,
    })
  }
</script>

<section class="catalog-grid-view" aria-label={mode === 'albums' ? 'Lưới Album' : 'Danh sách Nghệ sĩ'}>
  {#if mode === 'albums'}
    <header class="section-header">
      <h2>ALBUM ({libraryStore.albums.length})</h2>
    </header>
    {#if libraryStore.albums.length === 0}
      <p class="empty-msg">Chưa có album nào trong thư viện.</p>
    {:else}
      <div class="album-grid">
        {#each libraryStore.albums as album (`${album.album_artist}::${album.album}`)}
          <article class="album-card">
            <div class="album-disc" aria-hidden="true">◉</div>
            <div class="album-info">
              <div class="album-name" title={album.album}>{album.album || 'Album chưa đặt tên'}</div>
              <div class="album-artist">{album.album_artist || 'Nghệ sĩ chưa rõ'}</div>
              <div class="album-meta">
                <span>{album.track_count} bài</span>
                {#if album.year}
                  <span>• {album.year}</span>
                {/if}
              </div>
            </div>
            <div class="album-actions">
              <button
                type="button"
                class="btn-card-primary"
                onclick={() => void playEntireAlbum(album)}
              >
                ▶ Phát Album
              </button>
              <button
                type="button"
                class="btn-card"
                onclick={() => openAlbumTracks(album)}
              >
                Xem bài
              </button>
            </div>
          </article>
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
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
    gap: 12px;
  }

  .album-card {
    background: var(--bg-surface);
    border: 1px solid var(--border-hairline);
    border-radius: 5px;
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .album-disc {
    font-size: 26px;
    color: var(--accent-gold);
    font-family: var(--font-mono);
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
  }

  .album-actions {
    display: flex;
    gap: 6px;
    margin-top: auto;
  }

  .btn-card-primary,
  .btn-card {
    flex: 1;
    padding: 5px 8px;
    font-size: 11.5px;
    border-radius: 3px;
    cursor: pointer;
    border: 1px solid var(--border-hairline);
  }

  .btn-card-primary {
    background: var(--accent-gold);
    color: #0b0d11;
    border-color: var(--accent-gold);
    font-weight: 600;
  }

  .btn-card {
    background: var(--bg-elevated);
    color: var(--text-primary);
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
  }

  .artist-row:hover {
    background: var(--bg-elevated);
  }

  .artist-stats {
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--text-secondary);
  }

  .empty-msg {
    color: var(--text-secondary);
    font-size: 13px;
  }
</style>
