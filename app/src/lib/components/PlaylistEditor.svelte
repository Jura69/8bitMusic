<script lang="ts">
  import PlaylistDetailPane from './playlist-editor/PlaylistDetailPane.svelte'
  import PlaylistSidebar from './playlist-editor/PlaylistSidebar.svelte'
</script>

<section class="playlist-editor" aria-label="Quản lý Playlist">
  <PlaylistSidebar />
  <PlaylistDetailPane />
</section>

<style>
  .playlist-editor {
    display: grid;
    grid-template-columns: 280px 1fr;
    height: 100%;
    min-height: 0;
  }
</style>
