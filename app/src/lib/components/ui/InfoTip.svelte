<script lang="ts">
  import type { Snippet } from 'svelte'
  import { tick } from 'svelte'
  import { COMMON_COPY_VI } from '../../api/copy/common-copy-vi'
  import {
    INFO_TIP_CLOSED,
    chooseInfoTipPlacement,
    clampInfoTipShift,
    isInfoTipOpen,
    reduceInfoTip,
    type InfoTipEvent,
    type InfoTipPlacement,
  } from '../../api/info-tip-logic'
  import Icon from './Icon.svelte'

  interface Props {
    text?: string
    children?: Snippet
    label?: string
    placement?: InfoTipPlacement
  }

  let { text = '', children, label = COMMON_COPY_VI.infoLabel, placement = 'up' }: Props = $props()

  const GAP_PX = 6
  const HOVER_CLOSE_DELAY_MS = 120
  const tipId = $props.id()
  let tipState = $state(INFO_TIP_CLOSED)
  let trigger = $state<HTMLButtonElement>()
  let bubble = $state<HTMLSpanElement>()
  let resolvedPlacement = $state<InfoTipPlacement>('up')
  let top = $state(0)
  let left = $state(0)
  let leaveTimer: ReturnType<typeof setTimeout> | null = null
  const open = $derived(isInfoTipOpen(tipState))

  function send(event: InfoTipEvent): void {
    tipState = reduceInfoTip(tipState, event)
  }

  function pointerEnter(): void {
    if (leaveTimer) clearTimeout(leaveTimer)
    leaveTimer = null
    send('pointerenter')
  }

  function pointerLeave(): void {
    if (leaveTimer) clearTimeout(leaveTimer)
    leaveTimer = setTimeout(() => {
      leaveTimer = null
      send('pointerleave')
    }, HOVER_CLOSE_DELAY_MS)
  }

  function moveToBody(node: HTMLElement): { destroy: () => void } {
    document.body.appendChild(node)
    return { destroy: () => node.remove() }
  }

  async function measure(): Promise<void> {
    await tick()
    if (!trigger || !bubble) return
    const t = trigger.getBoundingClientRect()
    const b = bubble.getBoundingClientRect()
    resolvedPlacement = chooseInfoTipPlacement(placement, {
      triggerTop: t.top,
      triggerBottom: t.bottom,
      tipHeight: b.height,
      viewportHeight: window.innerHeight,
      margin: GAP_PX,
    })
    const centerX = t.left + t.width / 2
    const shift = clampInfoTipShift({ triggerCenterX: centerX, tipWidth: b.width, viewportWidth: window.innerWidth })
    left = centerX - b.width / 2 + shift
    top = resolvedPlacement === 'up' ? t.top - GAP_PX - b.height : t.bottom + GAP_PX
  }

  $effect(() => {
    if (!open) return
    void measure()
    const remeasure = (): void => void measure()
    window.addEventListener('resize', remeasure)
    window.addEventListener('scroll', remeasure, true)
    return () => {
      window.removeEventListener('resize', remeasure)
      window.removeEventListener('scroll', remeasure, true)
    }
  })

  $effect(() => {
    if (!tipState.pinned) return
    const onPointerDown = (e: PointerEvent): void => {
      const target = e.target as Node
      if (!trigger?.contains(target) && !bubble?.contains(target)) send('outside')
    }
    const onKeyDown = (e: KeyboardEvent): void => {
      if (e.key === 'Escape') send('escape')
    }
    document.addEventListener('pointerdown', onPointerDown, true)
    document.addEventListener('keydown', onKeyDown)
    return () => {
      document.removeEventListener('pointerdown', onPointerDown, true)
      document.removeEventListener('keydown', onKeyDown)
    }
  })

  $effect(() => () => {
    if (leaveTimer) clearTimeout(leaveTimer)
  })

  function handleClick(e: MouseEvent): void {
    e.stopPropagation()
    send('click')
  }

  function handleKeydown(e: KeyboardEvent): void {
    if (e.key === 'Escape' && open) {
      e.stopPropagation()
      e.preventDefault()
      send('escape')
    }
  }
</script>

<button
  type="button"
  class="info-tip-trigger"
  class:info-tip-pinned={tipState.pinned}
  bind:this={trigger}
  aria-label={label}
  aria-expanded={tipState.pinned}
  aria-describedby={tipId}
  onclick={handleClick}
  onfocus={() => send('focus')}
  onblur={() => send('blur')}
  onkeydown={handleKeydown}
  onpointerenter={pointerEnter}
  onpointerleave={pointerLeave}
>
  <Icon name="info" size={14} />
</button>
<span
  id={tipId}
  role="tooltip"
  class="info-tip-bubble"
  hidden={!open}
  bind:this={bubble}
  use:moveToBody
  style:top={`${top}px`}
  style:left={`${left}px`}
  onpointerenter={pointerEnter}
  onpointerleave={pointerLeave}
>
  {#if children}
    {@render children()}
  {:else}
    {text}
  {/if}
</span>

<style>
  .info-tip-trigger {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    width: 20px;
    height: 20px;
    padding: 0;
    border: none;
    border-radius: 50%;
    background: transparent;
    color: var(--text-muted);
    cursor: help;
    vertical-align: middle;
  }

  .info-tip-trigger:hover,
  .info-tip-trigger:focus-visible,
  .info-tip-pinned {
    color: var(--text-primary);
  }

  .info-tip-trigger:focus-visible {
    outline: 2px solid var(--accent-gold);
    outline-offset: 1px;
  }

  .info-tip-bubble {
    position: fixed;
    z-index: 1000;
    width: max-content;
    max-width: 280px;
    padding: 8px 10px;
    border: 1px solid var(--border-hairline);
    border-radius: 6px;
    background: var(--bg-surface);
    color: var(--text-secondary);
    font-family: var(--font-sans);
    font-size: 12.5px;
    font-weight: 400;
    line-height: 1.45;
    text-align: left;
    text-transform: none;
    letter-spacing: normal;
    white-space: normal;
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.45);
  }

  .info-tip-bubble[hidden] {
    display: none;
  }
</style>
