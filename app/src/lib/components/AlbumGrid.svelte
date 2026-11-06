<script lang="ts">
  import { sortAndFilterAlbums } from '../api/album-sort-filter'
  import { LIBRARY_COPY_VI as COPY } from '../api/copy/library-copy-vi'
  import type { AlbumDto } from '../api/types'
  import { fetchAllAlbumTracks, libraryStore } from '../stores/library.svelte'
  import { playerStore } from '../stores/player.svelte'
  import { uiPrefsStore } from '../stores/ui-prefs.svelte'
  import AlbumCard from './AlbumCard.svelte'
  import AlbumGridToolbar from './library-views/AlbumGridToolbar.svelte'
  import LibraryEmptyState from './library-views/LibraryEmptyState.svelte'

  const visibleAlbums = $derived(sortAndFilterAlbums(libraryStore.albums, uiPrefsStore.albumSort, uiPrefsStore.albumFilter))

  async function playEntireAlbum(album: AlbumDto): Promise<void> {
    const tracks = await fetchAllAlbumTracks(album)
    await playerStore.loadAndPlay(
      tracks.map((t) => t.id),
      0,
    )
  }
</script>

<section class="catalog-grid-view" aria-label={COPY.albumsTitle}>
  {#if libraryStore.albums.length === 0}
    <LibraryEmptyState message={COPY.emptyAlbums} icon="album" />
  {:else}
    <AlbumGridToolbar count={visibleAlbums.length} />
    {#if visibleAlbums.length === 0}
      <LibraryEmptyState message={COPY.emptyFiltered} icon="album" onClearFilter={() => uiPrefsStore.setAlbumFilter('all')} />
    {:else}
      <div class="album-grid">
        {#each visibleAlbums as album (`${album.album_artist}::${album.album}`)}
          <AlbumCard {album} onOpen={(a) => void libraryStore.openAlbumDetail(a)} onPlay={playEntireAlbum} />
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

  .album-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(192px, 1fr));
    gap: 14px;
  }
</style>
