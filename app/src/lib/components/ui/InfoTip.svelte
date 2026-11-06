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

  const tipId = $props.id()
  let tipState = $state(INFO_TIP_CLOSED)
  let root = $state<HTMLSpanElement>()
  let trigger = $state<HTMLButtonElement>()
  let bubble = $state<HTMLSpanElement>()
  let resolvedPlacement = $state<InfoTipPlacement>('up')
  let shift = $state(0)
  const open = $derived(isInfoTipOpen(tipState))

  function send(event: InfoTipEvent): void {
    tipState = reduceInfoTip(tipState, event)
  }

  async function measure(): Promise<void> {
    resolvedPlacement = placement
    shift = 0
    await tick()
    if (!trigger || !bubble) return
    const t = trigger.getBoundingClientRect()
    const b = bubble.getBoundingClientRect()
    resolvedPlacement = chooseInfoTipPlacement(placement, {
      triggerTop: t.top,
      triggerBottom: t.bottom,
      tipHeight: b.height,
      viewportHeight: window.innerHeight,
    })
    shift = clampInfoTipShift({
      triggerCenterX: t.left + t.width / 2,
      tipWidth: b.width,
      viewportWidth: window.innerWidth,
    })
  }

  $effect(() => {
    if (open) void measure()
  })

  $effect(() => {
    if (!tipState.pinned) return
    const onPointerDown = (e: PointerEvent): void => {
      if (root && !root.contains(e.target as Node)) send('outside')
    }
    document.addEventListener('pointerdown', onPointerDown, true)
    return () => document.removeEventListener('pointerdown', onPointerDown, true)
  })

  function handleKeydown(e: KeyboardEvent): void {
    if (e.key === 'Escape' && open) {
      e.stopPropagation()
      e.preventDefault()
      send('escape')
    }
  }
</script>

<span
  class="info-tip"
  bind:this={root}
  role="presentation"
  onpointerenter={() => send('pointerenter')}
  onpointerleave={() => send('pointerleave')}
>
  <button
    type="button"
    class="info-tip-trigger"
    class:info-tip-pinned={tipState.pinned}
    bind:this={trigger}
    aria-label={label}
    aria-expanded={tipState.pinned}
    aria-describedby={tipId}
    onclick={() => send('click')}
    onfocus={() => send('focus')}
    onblur={() => send('blur')}
    onkeydown={handleKeydown}
  >
    <Icon name="info" size={14} />
  </button>
  <span
    id={tipId}
    role="tooltip"
    class="info-tip-bubble"
    class:info-tip-up={resolvedPlacement === 'up'}
    class:info-tip-down={resolvedPlacement === 'down'}
    hidden={!open}
    bind:this={bubble}
    style:--info-tip-shift={`${shift}px`}
  >
    {#if children}
      {@render children()}
    {:else}
      {text}
    {/if}
  </span>
</span>

<style>
  .info-tip {
    position: relative;
    display: inline-flex;
    align-items: center;
    vertical-align: middle;
  }

  .info-tip-trigger {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
    padding: 0;
    border: none;
    border-radius: 50%;
    background: transparent;
    color: var(--text-muted);
    cursor: help;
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
    position: absolute;
    left: 50%;
    z-index: 60;
    width: max-content;
    max-width: 280px;
    padding: 8px 10px;
    border: 1px solid var(--border-hairline);
    border-radius: 6px;
    background: var(--bg-surface);
    color: var(--text-secondary);
    font-size: 12.5px;
    font-weight: 400;
    line-height: 1.45;
    text-align: left;
    text-transform: none;
    letter-spacing: normal;
    white-space: normal;
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.45);
    transform: translateX(calc(-50% + var(--info-tip-shift, 0px)));
  }

  .info-tip-bubble[hidden] {
    display: none;
  }

  .info-tip-bubble::before {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    height: 8px;
  }

  .info-tip-up {
    bottom: calc(100% + 6px);
  }

  .info-tip-up::before {
    top: 100%;
  }

  .info-tip-down {
    top: calc(100% + 6px);
  }

  .info-tip-down::before {
    bottom: 100%;
  }
</style>
