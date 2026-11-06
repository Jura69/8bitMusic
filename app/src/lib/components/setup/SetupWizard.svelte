<script lang="ts">
  import { onMount } from 'svelte'
  import { OUTPUT_MODE_UI_COPY_VI } from '../../api/copy/output-mode-copy-vi'
  import { SETTINGS_COPY_VI } from '../../api/copy/settings-copy-vi'
  import { SETUP_COPY_VI as COPY } from '../../api/copy/setup-copy-vi'
  import { compatStore, currentOutputMode } from '../../stores/compat.svelte'
  import { endpointVolumeStore } from '../../stores/endpoint-volume.svelte'
  import { outputChoiceStore, pickAsioDriver, resolveModeContext } from '../../stores/output-choice.svelte'
  import { playerStore } from '../../stores/player.svelte'
  import { expectedVolumeEndpoint, setupWizardStore as wiz } from '../../stores/setup-wizard.svelte'
  import SetupDone from './SetupDone.svelte'
  import SetupStepDevice from './SetupStepDevice.svelte'
  import SetupStepMode from './SetupStepMode.svelte'
  import SetupStepVolume from './SetupStepVolume.svelte'

  let dialogEl = $state<HTMLDivElement | null>(null)
  let confirmExit = $state(false)
  let freshSetup = $state(false)
  let ready = $state(false)
  let initialEndpointId = $state<string | null>(null)
  let recommendedFor = $state<string | null | undefined>(undefined)

  const currentMode = $derived(currentOutputMode(playerStore.backend, compatStore.effectiveBackend))
  const currentAsioDriver = $derived(playerStore.backend === 'asio' ? playerStore.deviceId : null)
  const windowsDefaultId = $derived(
    playerStore.backend === 'asio' ? null : (playerStore.devices.find((d) => d.is_default)?.id ?? compatStore.effectiveDeviceId),
  )
  const ctx = $derived(resolveModeContext(wiz.selectedEndpointId, outputChoiceStore.asioDrivers, windowsDefaultId))
  const deviceName = $derived(
    outputChoiceStore.endpoints.find((e) => e.id === ctx.resolvedEndpointId)?.name ?? SETTINGS_COPY_VI.windowsDefault,
  )
  const asioDriver = $derived(pickAsioDriver(wiz.selectedDriver, ctx.candidates, currentAsioDriver, ctx.driverOptions))
  const volumeMode = $derived(wiz.modeApplied ? wiz.selectedMode : currentMode)
  const expectedEndpoint = $derived(
    expectedVolumeEndpoint(
      volumeMode,
      wiz.selectedEndpointId,
      volumeMode === 'asio' ? (wiz.modeApplied ? asioDriver : currentAsioDriver) : null,
      outputChoiceStore.asioDrivers,
      wiz.modeApplied ? compatStore.effectiveDeviceId : windowsDefaultId,
    ),
  )
  const stepNumber = $derived(wiz.step === 'done' ? null : wiz.step)

  function exitWizard(): void {
    endpointVolumeStore.dismissConsent(expectedEndpoint)
    wiz.finish()
  }

  async function reload(): Promise<void> {
    await compatStore.refreshCompatState()
    await outputChoiceStore.loadAll()
  }

  async function preselect(): Promise<void> {
    try {
      await applyCurrentChoice()
    } finally {
      ready = true
    }
  }

  async function applyCurrentChoice(): Promise<void> {
    await reload()
    const current = await outputChoiceStore.currentChoice()
    const asioEndpoint = outputChoiceStore.asioDrivers.find((d) => d.id === current.asioDriver)?.endpoint_id ?? null
    wiz.selectedEndpointId = current.mode === 'asio' ? asioEndpoint : current.endpointId
    initialEndpointId = wiz.selectedEndpointId
    wiz.selectedDriver = null
    freshSetup = current.mode === 'exclusive' && current.endpointId === null
    wiz.selectedMode = freshSetup ? ctx.recommended : current.mode
  }

  $effect(() => {
    if (wiz.step !== 2 || !freshSetup || recommendedFor === ctx.resolvedEndpointId) return
    recommendedFor = ctx.resolvedEndpointId
    wiz.selectedMode = ctx.recommended
  })

  function skipDevice(): void {
    wiz.selectedEndpointId = initialEndpointId
    wiz.selectedDriver = null
    wiz.next()
  }

  async function continueFromMode(): Promise<void> {
    const mode = wiz.selectedMode ?? ctx.recommended
    wiz.selectedMode = mode
    await wiz.continueFromMode(() =>
      outputChoiceStore.applyMode(wiz.selectedEndpointId, mode, mode === 'asio' ? asioDriver : null),
    )
  }

  function focusables(): HTMLElement[] {
    if (!dialogEl) return []
    return Array.from(
      dialogEl.querySelectorAll<HTMLElement>('button:not(:disabled), input, select, [tabindex="0"], summary'),
    )
  }

  function handleKeydown(e: KeyboardEvent): void {
    if (e.key === 'Escape') {
      e.preventDefault()
      e.stopPropagation()
      confirmExit = !confirmExit
      return
    }
    if (e.key === 'Tab') {
      const items = focusables()
      if (items.length === 0) return
      const [first, last] = [items[0], items[items.length - 1]]
      if (e.shiftKey && document.activeElement === first) {
        e.preventDefault()
        last.focus()
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault()
        first.focus()
      }
    }
  }

  onMount(() => {
    void preselect()
    dialogEl?.focus()
  })
</script>

<div class="setup-backdrop" role="presentation">
  <div
    bind:this={dialogEl}
    class="setup-frame"
    role="dialog"
    aria-modal="true"
    aria-labelledby="setup-step-title"
    tabindex="-1"
    onkeydown={handleKeydown}
  >
    <header class="setup-header">
      <span class="setup-title">{COPY.title}</span>
      {#if stepNumber !== null}
        <span class="setup-progress">{COPY.progress(stepNumber)}</span>
      {/if}
    </header>

    {#if confirmExit}
      <div class="setup-exit" role="alertdialog" aria-label={COPY.exitConfirm}>
        <p>{COPY.exitConfirm}</p>
        <div class="setup-nav">
          <button type="button" class="btn-secondary" onclick={() => (confirmExit = false)}>{COPY.exitConfirmNo}</button>
          <button type="button" class="btn-primary" onclick={exitWizard}>{COPY.exitConfirmYes}</button>
        </div>
      </div>
    {/if}

    <div class="setup-body">
      {#if !ready}
        <p id="setup-step-title" class="setup-loading" role="status">{COPY.volumeChecking}</p>
      {:else if wiz.step === 1}
        <SetupStepDevice onReload={() => void reload()} />
      {:else if wiz.step === 2}
        <SetupStepMode
          {deviceName}
          recommended={ctx.recommended}
          {currentMode}
          appliesToName={wiz.selectedEndpointId === null
            ? (ctx.resolvedEndpointId ? deviceName : OUTPUT_MODE_UI_COPY_VI.windowsDefaultDevice)
            : null}
          driverOptions={ctx.driverOptions}
          {asioDriver}
        />
      {:else if wiz.step === 3}
        <SetupStepVolume
          mode={volumeMode}
          expectedEndpointId={expectedEndpoint}
          asioDriver={volumeMode === 'asio' ? asioDriver : null}
          onPaired={() => void reload()}
        />
      {:else}
        <SetupDone />
      {/if}
    </div>

    {#if wiz.step === 1}
      <footer class="setup-nav">
        <button type="button" class="btn-ghost" disabled={!ready} onclick={skipDevice}>{COPY.skip}</button>
        <button type="button" class="btn-primary" disabled={!ready} onclick={() => wiz.next()}>{COPY.next}</button>
      </footer>
    {:else if wiz.step === 2}
      <footer class="setup-nav">
        <button type="button" class="btn-ghost" disabled={outputChoiceStore.applying} onclick={() => wiz.skipMode()}>
          {COPY.skip}
        </button>
        <button type="button" class="btn-secondary" disabled={outputChoiceStore.applying} onclick={() => wiz.back()}>
          {COPY.back}
        </button>
        <button type="button" class="btn-primary" disabled={outputChoiceStore.applying} onclick={() => void continueFromMode()}>
          {COPY.next}
        </button>
      </footer>
    {/if}
  </div>
</div>

<style>
  .setup-backdrop {
    position: fixed;
    inset: 0;
    z-index: 200;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
    background: var(--bg-chassis);
  }
  .setup-frame {
    width: min(640px, 100%);
    max-height: 100%;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 22px 24px;
    border: 1px solid var(--border-hairline);
    border-radius: 10px;
    background: var(--bg-surface);
    color: var(--text-primary);
  }
  .setup-frame:focus {
    outline: none;
  }
  .setup-header {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--border-hairline);
  }
  .setup-title {
    font-family: var(--font-display);
    font-size: 15px;
    color: var(--text-secondary);
  }
  .setup-progress {
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--text-muted);
  }
  .setup-loading {
    margin: 0;
    font-size: 13px;
    color: var(--text-secondary);
  }
  .setup-body {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .setup-exit {
    padding: 10px 12px;
    border: 1px solid var(--badge-warn-fg);
    border-radius: 6px;
    background: var(--badge-warn-bg);
  }
  .setup-exit p {
    margin: 0 0 8px;
    font-size: 13px;
    color: var(--badge-warn-fg);
  }
  .setup-nav {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  .btn-primary,
  .btn-secondary,
  .btn-ghost {
    border-radius: 4px;
    padding: 7px 16px;
    font-size: 13px;
    cursor: pointer;
  }
  .btn-primary {
    background: var(--accent-gold);
    color: #0b0d11;
    border: 1px solid var(--accent-gold);
    font-weight: 600;
  }
  .btn-secondary {
    background: var(--bg-elevated);
    color: var(--text-primary);
    border: 1px solid var(--border-hairline);
  }
  .btn-ghost {
    margin-right: auto;
    background: transparent;
    color: var(--text-secondary);
    border: 1px solid transparent;
  }
  .btn-primary:disabled,
  .btn-secondary:disabled,
  .btn-ghost:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
</style>
