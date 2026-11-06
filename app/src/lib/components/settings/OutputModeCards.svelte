<script lang="ts">
  import { OUTPUT_MODE_COPY_VI, OUTPUT_MODE_UI_COPY_VI as UI } from '../../api/copy/output-mode-copy-vi'
  import { SAFETY_COPY_VI } from '../../api/copy/safety-copy-vi'
  import type { OutputDeviceDto, OutputMode } from '../../api/types'
  import { shouldShowBypassSafety } from '../../stores/output-choice.svelte'
  import InfoTip from '../ui/InfoTip.svelte'

  interface Props {
    selected: OutputMode | null
    recommended: OutputMode | null
    currentMode: OutputMode | null
    appliesToName?: string | null
    asioDrivers: readonly OutputDeviceDto[]
    asioDriver: string | null
    busy?: boolean
    onSelect: (mode: OutputMode) => void
    onDriverChange: (driver: string) => void
  }

  let {
    selected,
    recommended,
    currentMode,
    appliesToName = null,
    asioDrivers,
    asioDriver,
    busy = false,
    onSelect,
    onDriverChange,
  }: Props = $props()

  const MODES: OutputMode[] = ['asio', 'exclusive', 'shared']
  const cardEls: HTMLDivElement[] = []
  let focusedMode = $state<OutputMode | null>(null)

  const asioAvailable = $derived(asioDrivers.length > 0)
  const enabledModes = $derived(MODES.filter((m) => m !== 'asio' || asioAvailable))
  const tentative = $derived(focusedMode ?? selected)
  const rovingMode = $derived(tentative && enabledModes.includes(tentative) ? tentative : enabledModes[0])
  const showBypassSafety = $derived(shouldShowBypassSafety(tentative, currentMode))

  function activate(mode: OutputMode): void {
    if (busy || !enabledModes.includes(mode)) return
    onSelect(mode)
  }

  function moveFocus(step: number): void {
    const from = enabledModes.indexOf(rovingMode)
    const next = enabledModes[(from + step + enabledModes.length) % enabledModes.length]
    focusedMode = next
    cardEls[MODES.indexOf(next)]?.focus()
  }

  function handleKeydown(e: KeyboardEvent, mode: OutputMode): void {
    if (e.target !== e.currentTarget) return
    if (e.key === 'ArrowDown' || e.key === 'ArrowRight' || e.key === 'ArrowUp' || e.key === 'ArrowLeft') {
      e.preventDefault()
      e.stopPropagation()
      moveFocus(e.key === 'ArrowDown' || e.key === 'ArrowRight' ? 1 : -1)
    } else if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault()
      e.stopPropagation()
      activate(mode)
    }
  }
</script>

<div class="mode-cards" role="radiogroup" aria-label={UI.sectionTitle} aria-busy={busy}>
  {#each MODES as mode, idx (mode)}
    {@const copy = OUTPUT_MODE_COPY_VI[mode]}
    {@const disabled = mode === 'asio' && !asioAvailable}
    <div
      bind:this={cardEls[idx]}
      class="mode-card"
      class:mode-selected={selected === mode}
      class:mode-disabled={disabled}
      role="radio"
      aria-checked={selected === mode}
      aria-disabled={disabled || busy}
      tabindex={mode === rovingMode && !disabled ? 0 : -1}
      onclick={() => activate(mode)}
      onkeydown={(e) => handleKeydown(e, mode)}
      onfocus={() => (focusedMode = mode)}
      onblur={() => (focusedMode = null)}
    >
      <span class="mode-dot" aria-hidden="true">{selected === mode ? '●' : '○'}</span>
      <div class="mode-body">
        <div class="mode-title">
          <span>{copy.label}</span>
          {#if recommended === mode}
            <span class="mode-recommended">{UI.recommended}</span>
          {/if}
          <InfoTip text={copy.info} />
        </div>
        <p class="mode-tagline">
          {#if disabled}
            {UI.asioNoDriver}
          {:else}
            {copy.tagline}
          {/if}
        </p>
        {#if disabled}
          <p class="mode-note">
            {UI.asioNoDriverInfo}
          </p>
        {/if}
        {#if mode !== 'asio' && appliesToName}
          <p class="mode-note">{UI.appliesTo(appliesToName)}</p>
        {/if}
        {#if mode === 'asio' && asioAvailable && asioDrivers.length > 1}
          <label class="mode-driver">
            <span>{UI.driverLabel}</span>
            <select
              value={asioDriver ?? ''}
              onclick={(e) => e.stopPropagation()}
              onkeydown={(e) => e.stopPropagation()}
              onchange={(e) => onDriverChange((e.currentTarget as HTMLSelectElement).value)}
            >
              {#each asioDrivers as d (d.id)}
                <option value={d.id}>{d.name} {d.is_wrapper ? UI.wrapperSuffix : ''}</option>
              {/each}
            </select>
          </label>
        {/if}
      </div>
    </div>
  {/each}
</div>

{#if showBypassSafety}
  <p class="mode-safety" role="note">{SAFETY_COPY_VI.thisModeMayBypassWindowsVolume}</p>
{/if}
{#if busy}
  <p class="mode-status" role="status">{UI.applying}</p>
{/if}

<style>
  .mode-cards {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .mode-card {
    display: flex;
    gap: 10px;
    padding: 10px 12px;
    border: 1px solid var(--border-hairline);
    border-radius: 6px;
    background: var(--bg-panel);
    cursor: pointer;
  }
  .mode-card:hover {
    border-color: var(--text-muted);
  }
  .mode-card:focus-visible {
    outline: 2px solid var(--accent-gold);
    outline-offset: 2px;
  }
  .mode-selected {
    border-color: var(--accent-gold);
    background: var(--bg-elevated);
  }
  .mode-disabled {
    opacity: 0.55;
    cursor: not-allowed;
  }
  .mode-dot {
    color: var(--accent-gold);
    font-size: 13px;
    line-height: 20px;
  }
  .mode-body {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .mode-title {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 13.5px;
    font-weight: 600;
    color: var(--text-primary);
  }
  .mode-recommended {
    padding: 1px 7px;
    border-radius: 10px;
    background: var(--badge-bp-bg);
    color: var(--badge-bp-fg);
    font-size: 11px;
    font-weight: 600;
  }
  .mode-tagline,
  .mode-note {
    margin: 0;
    font-size: 12.5px;
    color: var(--text-secondary);
  }
  .mode-note {
    color: var(--text-muted);
  }
  .mode-driver {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 4px;
    font-size: 12px;
    color: var(--text-secondary);
  }
  .mode-driver select {
    padding: 3px 6px;
    border-radius: 4px;
    border: 1px solid var(--border-hairline);
    background: var(--bg-chassis);
    color: var(--text-primary);
  }
  .mode-safety {
    margin: 8px 0 0;
    padding: 6px 8px;
    border-left: 3px solid var(--badge-warn-fg);
    border-radius: 3px;
    background: var(--badge-warn-bg);
    color: var(--badge-warn-fg);
    font-size: 12.5px;
  }
  .mode-status {
    margin: 6px 0 0;
    font-size: 12px;
    color: var(--text-secondary);
  }
</style>
