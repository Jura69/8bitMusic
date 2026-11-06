<script lang="ts">
  import { FILLED_ICONS, ICON_PATHS, type IconName } from '../../api/icon-paths'

  interface Props {
    name: IconName
    size?: number
  }

  let { name, size = 16 }: Props = $props()
  const filled = $derived(FILLED_ICONS.has(name))
</script>

<svg
  class="icon"
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill={filled ? 'currentColor' : 'none'}
  stroke="currentColor"
  stroke-width="2"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  focusable="false"
>
  {#each ICON_PATHS[name] as d (d)}
    <path {d} />
  {/each}
</svg>

<style>
  .icon {
    display: inline-block;
    flex-shrink: 0;
    vertical-align: middle;
  }
</style>
