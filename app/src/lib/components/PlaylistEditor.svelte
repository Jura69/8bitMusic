<script lang="ts">
  import { LIBRARY_COPY_VI } from '../api/copy/library-copy-vi'
  import PlaylistDetailPane from './playlist-editor/PlaylistDetailPane.svelte'
</script>

<section class="playlist-editor" aria-label={LIBRARY_COPY_VI.playlistAria}>
  <PlaylistDetailPane />
</section>

<style>
  .playlist-editor {
    height: 100%;
    min-height: 0;
  }
</style>
