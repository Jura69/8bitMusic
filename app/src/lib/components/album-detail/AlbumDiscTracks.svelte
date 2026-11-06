<script lang="ts">
  import { LIBRARY_COPY_VI } from '../../api/copy/library-copy-vi'
  import { formatDurationMs, type TrackDto } from '../../api/types'
  import { playerStore } from '../../stores/player.svelte'
  import { playlistsStore } from '../../stores/playlists.svelte'
  import Icon from '../ui/Icon.svelte'
  import InfoTip from '../ui/InfoTip.svelte'

  export interface DiscGroup {
    discNo: number
    tracks: TrackDto[]
  }

  interface Props {
    groups: DiscGroup[]
    onPlayTrack: (trackId: number) => void
    onAddTrackToPlaylist: (trackId: number) => void
  }

  let { groups, onPlayTrack, onAddTrackToPlaylist }: Props = $props()
</script>

<div class="album-discs">
  {#each groups as group (group.discNo)}
    <section class="disc-section" aria-label={LIBRARY_COPY_VI.discHeading(group.discNo)}>
      {#if groups.length > 1}
        <h3 class="disc-heading">{LIBRARY_COPY_VI.discHeading(group.discNo)}</h3>
      {/if}

      <div class="disc-table" role="table" aria-label={`Danh sách bài đĩa ${group.discNo}`}>
        <div class="disc-row disc-header" role="row">
          <span class="c-no">#</span>
          <span class="c-title">{LIBRARY_COPY_VI.colTitle}</span>
          <span class="c-artist">{LIBRARY_COPY_VI.colArtist}</span>
          <span class="c-spec">{LIBRARY_COPY_VI.colFormat}</span>
          <span class="c-dur">{LIBRARY_COPY_VI.colDuration}</span>
          <span class="c-act"></span>
        </div>

        {#each group.tracks as track, idx (track.id)}
          <div
            class="disc-row"
            class:row-playing={playerStore.trackId === track.id}
            role="row"
          >
            <span class="c-no">{track.track_no ?? idx + 1}</span>
            <span class="c-title" title={track.title}>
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
            <span class="c-artist" title={track.artist}>{track.artist || '—'}</span>
            <span class="c-spec">{track.format_label}</span>
            <span class="c-dur">{formatDurationMs(track.duration_ms)}</span>
            <span class="c-act">
              <button
                type="button"
                class="row-btn"
                onclick={() => onPlayTrack(track.id)}
                aria-label={LIBRARY_COPY_VI.playTrackAria(track.title)}
              >
                <Icon name="play" size={12} />
              </button>
              {#if playlistsStore.playlists.length > 0}
                <button
                  type="button"
                  class="row-btn"
                  onclick={() => onAddTrackToPlaylist(track.id)}
                  aria-label={LIBRARY_COPY_VI.addToPlaylistAria(track.title)}
                >
                  <Icon name="plus" size={13} />
                </button>
              {/if}
            </span>
          </div>
        {/each}
      </div>
    </section>
  {/each}
</div>

<style>
  .album-discs {
    display: flex;
    flex-direction: column;
    gap: 18px;
    padding: 16px 24px 28px;
  }

  .disc-heading {
    font-family: var(--font-display);
    font-size: 12.5px;
    letter-spacing: 0.08em;
    color: var(--accent-gold);
    margin: 0 0 8px;
  }

  .disc-table {
    border: 1px solid var(--border-hairline);
    border-radius: 5px;
    overflow: hidden;
    background: var(--bg-panel);
  }

  .disc-row {
    display: grid;
    grid-template-columns: 44px 1.6fr 1.1fr 185px 76px 86px;
    align-items: center;
    gap: 10px;
    padding: 0 14px;
    height: 36px;
    border-bottom: 1px solid rgba(38, 47, 63, 0.55);
    font-size: 13px;
  }

  .disc-row:last-child {
    border-bottom: none;
  }

  .disc-header {
    height: 32px;
    background: var(--bg-surface);
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .disc-row:not(.disc-header):hover {
    background: var(--bg-elevated);
  }

  .row-playing {
    background: rgba(224, 159, 90, 0.14);
    color: var(--accent-gold);
  }

  .c-no,
  .c-spec,
  .c-dur {
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--text-secondary);
    font-variant-numeric: tabular-nums;
  }

  .c-title,
  .c-artist {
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
    color: var(--badge-err-fg);
    font-size: 11px;
    margin-left: 4px;
  }

  .c-act {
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
</style>
