<script lang="ts">
  import { COMMON_COPY_VI } from '../../api/copy/common-copy-vi'
  import { LIBRARY_COPY_VI as COPY } from '../../api/copy/library-copy-vi'
  import { libraryStore } from '../../stores/library.svelte'
  import CoverImage from '../CoverImage.svelte'
  import LibraryEmptyState from './LibraryEmptyState.svelte'
</script>

<section class="artist-view" aria-labelledby="artists-title">
  <header class="view-header">
    <h2 id="artists-title">
      {COPY.artistsTitle}
      <span class="count">{libraryStore.artists.length}</span>
    </h2>
  </header>

  {#if libraryStore.artists.length === 0}
    <LibraryEmptyState message={COPY.emptyArtists} icon="artist" />
  {:else}
    <div class="artist-grid">
      {#each libraryStore.artists as artist (artist.artist)}
        {@const name = artist.artist || COMMON_COPY_VI.unknownArtist}
        <button type="button" class="artist-card" onclick={() => void libraryStore.openArtistDetail(artist.artist)}>
          <span class="artist-cover">
            <CoverImage
              coverId={artist.cover_id}
              dominantColor={artist.dominant_color}
              size="s"
              px={140}
              rounded={70}
              alt={name}
            />
          </span>
          <span class="artist-name">{name}</span>
          <span class="artist-meta">{COPY.albumCount(artist.album_count)}</span>
        </button>
      {/each}
    </div>
  {/if}
</section>

<style>
  .artist-view {
    padding: 16px 20px;
    overflow-y: auto;
    height: 100%;
    box-sizing: border-box;
  }
  .view-header h2 {
    display: flex;
    align-items: baseline;
    gap: 8px;
    margin: 0 0 14px;
    font-family: var(--font-display);
    font-size: 18px;
    color: var(--text-primary);
  }
  .count {
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--text-muted);
  }
  .artist-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 18px;
  }
  .artist-card {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 10px 6px;
    border-radius: 8px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-primary);
    cursor: pointer;
    text-align: center;
  }
  .artist-card:hover {
    background: var(--bg-surface);
  }
  .artist-card:focus-visible {
    outline: 2px solid var(--accent-gold);
    outline-offset: 2px;
  }
  .artist-cover {
    width: 140px;
    height: 140px;
    border-radius: 50%;
    overflow: hidden;
  }
  .artist-name {
    max-width: 100%;
    font-size: 13.5px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .artist-meta {
    font-size: 12px;
    color: var(--text-muted);
  }
</style>
