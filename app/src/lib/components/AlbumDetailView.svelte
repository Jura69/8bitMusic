<script lang="ts">
  import { apiPlayerLoad } from '../api/commands'
  import { COMMON_COPY_VI } from '../api/copy/common-copy-vi'
  import { LIBRARY_COPY_VI as COPY } from '../api/copy/library-copy-vi'
  import { sanitizeDominantColor } from '../api/cover-url'
  import { formatDurationMs, type TrackDto } from '../api/types'
  import { libraryStore } from '../stores/library.svelte'
  import { playerStore } from '../stores/player.svelte'
  import { playlistsStore } from '../stores/playlists.svelte'
  import CoverImage from './CoverImage.svelte'
  import Icon from './ui/Icon.svelte'
  import AlbumDiscTracks, { type DiscGroup } from './album-detail/AlbumDiscTracks.svelte'

  let queueFeedback = $state<string | null>(null)

  const album = $derived(libraryStore.selectedAlbum)
  const tracks = $derived(libraryStore.albumDetailTracks)
  const albumTitle = $derived(album?.album || COMMON_COPY_VI.untitledAlbum)
  const artistName = $derived(album?.album_artist || COMMON_COPY_VI.unknownArtist)
  const coverId = $derived(album?.cover_id ?? tracks[0]?.cover_id ?? null)
  const domColor = $derived(album?.dominant_color ?? tracks[0]?.dominant_color ?? null)
  const headerGradient = $derived(
    `linear-gradient(135deg, ${sanitizeDominantColor(domColor) ?? '#181d27'} 0%, var(--bg-panel) 78%)`,
  )
  const totalDurationMs = $derived(tracks.reduce((acc, t) => acc + t.duration_ms, 0))
  const dominantFormat = $derived(resolveDominantFormat(tracks))
  const discGroups = $derived(groupTracksByDisc(tracks))
  const allTrackIds = $derived(tracks.map((t) => t.id))

  function resolveDominantFormat(list: TrackDto[]): string {
    if (list.length === 0) return '—'
    const counts: Record<string, number> = {}
    let best = list[0].format_label
    let bestCount = 0
    for (const t of list) {
      const next = (counts[t.format_label] ?? 0) + 1
      counts[t.format_label] = next
      if (next > bestCount) {
        bestCount = next
        best = t.format_label
      }
    }
    return best
  }

  function groupTracksByDisc(list: TrackDto[]): DiscGroup[] {
    const byDisc: Record<number, TrackDto[]> = {}
    for (const t of list) {
      const d = t.disc_no && t.disc_no > 0 ? t.disc_no : 1
      byDisc[d] = [...(byDisc[d] ?? []), t]
    }
    return Object.entries(byDisc)
      .map(([d, discTracks]) => ({ discNo: Number(d), tracks: discTracks }))
      .sort((a, b) => a.discNo - b.discNo)
  }

  async function handlePlayAlbum(): Promise<void> {
    if (allTrackIds.length > 0) await playerStore.loadAndPlay(allTrackIds, 0)
  }

  async function handleQueueAlbum(): Promise<void> {
    if (allTrackIds.length === 0) return
    try {
      await apiPlayerLoad(allTrackIds, 0)
      await playerStore.refreshSnapshot()
      queueFeedback = COPY.addedToQueue(allTrackIds.length)
    } catch (err) {
      playerStore.errorBanner = String(err)
    }
  }

  async function handleAddAlbumToPlaylist(): Promise<void> {
    const pid = playlistsStore.selectedPlaylistId ?? playlistsStore.playlists[0]?.id ?? null
    if (pid === null || allTrackIds.length === 0) return
    await playlistsStore.addTracks(pid, allTrackIds)
    queueFeedback = COPY.addedToPlaylist(allTrackIds.length)
  }

  function handlePlayTrack(trackId: number): void {
    const idx = allTrackIds.indexOf(trackId)
    void playerStore.loadAndPlay(allTrackIds, idx >= 0 ? idx : 0)
  }

  function handleAddTrackToPlaylist(trackId: number): void {
    const pid = playlistsStore.selectedPlaylistId ?? playlistsStore.playlists[0]?.id ?? null
    if (pid !== null) void playlistsStore.addTracks(pid, [trackId])
  }
</script>

<section class="album-detail-view" aria-label={COPY.albumDetailAria(albumTitle)}>
  <header class="album-hero" style={`background: ${headerGradient};`}>
    <button type="button" class="btn-back" aria-keyshortcuts="Escape" onclick={() => libraryStore.closeAlbumDetail()}>
      <Icon name="chevron" size={14} />
      {COMMON_COPY_VI.back}
    </button>

    <div class="hero-main">
      <CoverImage
        {coverId}
        dominantColor={domColor}
        size="l"
        px={176}
        rounded={6}
        alt={COPY.coverAlt(albumTitle)}
      />

      <div class="hero-meta">
        <span class="hero-eyebrow">{COPY.albumEyebrow}</span>
        <h2 class="hero-title">{albumTitle}</h2>
        <div class="hero-artist">{artistName}</div>

        <div class="hero-specs">
          {#if album?.year}<span>{album.year}</span><span>•</span>{/if}
          <span>{COPY.trackCount(tracks.length || album?.track_count || 0)}</span>
          <span>•</span>
          <span>{formatDurationMs(totalDurationMs)}</span>
          <span>•</span>
          <span class="spec-badge">{dominantFormat}</span>
        </div>

        <div class="hero-actions">
          <button type="button" class="btn-primary" onclick={() => void handlePlayAlbum()}>
            <Icon name="play" size={13} />
            {COPY.playAlbum}
          </button>
          <button type="button" class="btn-secondary" onclick={() => void handleQueueAlbum()}>
            <Icon name="plus" size={13} />
            {COPY.addToQueue}
          </button>
          <button
            type="button"
            class="btn-secondary"
            disabled={playlistsStore.playlists.length === 0}
            onclick={() => void handleAddAlbumToPlaylist()}
          >
            <Icon name="plus" size={13} />
            {COPY.addToPlaylist}
          </button>
          {#if queueFeedback}
            <span class="action-feedback" role="status">{queueFeedback}</span>
          {/if}
        </div>
      </div>
    </div>
  </header>

  <AlbumDiscTracks
    groups={discGroups}
    onPlayTrack={handlePlayTrack}
    onAddTrackToPlaylist={handleAddTrackToPlaylist}
  />
</section>

<style>
  .album-detail-view { height: 100%; overflow-y: auto; display: flex; flex-direction: column; }
  .album-hero {
    padding: 16px 24px 22px;
    border-bottom: 1px solid var(--border-hairline);
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .btn-back {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    align-self: flex-start;
    background: var(--bg-surface);
    color: var(--text-primary);
    border: 1px solid var(--border-hairline);
    border-radius: 4px;
    padding: 5px 12px;
    font-size: 12px;
    cursor: pointer;
  }
  .btn-back:focus-visible, .btn-primary:focus-visible, .btn-secondary:focus-visible {
    outline: 2px solid var(--accent-gold);
    outline-offset: 2px;
  }
  .hero-main { display: flex; align-items: flex-end; gap: 22px; flex-wrap: wrap; }
  .hero-meta { display: flex; flex-direction: column; gap: 6px; min-width: 240px; flex: 1; }
  .hero-eyebrow { font-size: 12px; color: var(--accent-gold); }
  .hero-title { font-family: var(--font-display); font-size: 24px; margin: 0; color: var(--text-primary); }
  .hero-artist { font-size: 14.5px; color: var(--text-secondary); font-weight: 600; }
  .hero-specs {
    display: flex; align-items: center; gap: 8px; flex-wrap: wrap;
    font-family: var(--font-mono); font-size: 12px; color: var(--text-secondary); font-variant-numeric: tabular-nums;
  }
  .spec-badge {
    background: var(--bg-surface); color: var(--accent-gold); border: 1px solid var(--border-hairline);
    padding: 2px 8px; border-radius: 3px;
  }
  .hero-actions { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; margin-top: 6px; }
  .btn-primary, .btn-secondary {
    display: inline-flex; align-items: center; gap: 6px;
    padding: 7px 14px; border-radius: 4px; font-size: 12.5px; cursor: pointer; border: 1px solid var(--border-hairline);
  }
  .btn-primary { background: var(--accent-gold); color: #0b0d11; border-color: var(--accent-gold); font-weight: 700; }
  .btn-secondary { background: var(--bg-surface); color: var(--text-primary); }
  .btn-secondary:disabled { opacity: 0.5; cursor: not-allowed; }
  .action-feedback { font-family: var(--font-mono); font-size: 11.5px; color: var(--badge-bp-fg); }
</style>
