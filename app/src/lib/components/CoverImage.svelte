<script lang="ts">
  import { coverUrl, sanitizeDominantColor, type CoverSize } from '../api/cover-url'

  interface Props {
    coverId?: string | null
    dominantColor?: string | null
    size?: CoverSize
    px?: number
    alt?: string
    rounded?: number
  }

  let {
    coverId = null,
    dominantColor = null,
    size = 's',
    px,
    alt = 'Ảnh bìa nhạc',
    rounded = 4,
  }: Props = $props()

  let failedUrl = $state<string | null>(null)

  const defaultPx = $derived(size === 'xs' ? 36 : size === 's' ? 140 : 320)
  const dim = $derived(px ?? defaultPx)
  const resolvedUrl = $derived(coverUrl(coverId, size))
  const bgColor = $derived(sanitizeDominantColor(dominantColor) ?? 'var(--bg-surface)')
  const showImg = $derived(resolvedUrl !== null && failedUrl !== resolvedUrl)
</script>

<div
  class="cover-frame"
  style={`width: ${dim}px; height: ${dim}px; border-radius: ${rounded}px; background-color: ${bgColor};`}
  role={showImg ? undefined : 'img'}
  aria-label={showImg ? undefined : alt}
>
  {#if showImg && resolvedUrl}
    <img
      class="cover-img"
      src={resolvedUrl}
      {alt}
      width={dim}
      height={dim}
      loading="lazy"
      decoding="async"
      onerror={() => {
        failedUrl = resolvedUrl
      }}
    />
  {:else}
    <span class="cover-glyph" aria-hidden="true">♪</span>
  {/if}
</div>

<style>
  .cover-frame {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    flex-shrink: 0;
    border: 1px solid var(--border-hairline);
    user-select: none;
  }

  .cover-img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .cover-glyph {
    font-family: var(--font-display);
    font-size: 16px;
    color: var(--text-muted);
    line-height: 1;
    opacity: 0.75;
  }
</style>
