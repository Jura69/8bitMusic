<script lang="ts">
  import { onMount } from 'svelte'
  import { COMMON_COPY_VI } from '../../api/copy/common-copy-vi'
  import { OUTPUT_MODE_UI_COPY_VI } from '../../api/copy/output-mode-copy-vi'
  import { SETTINGS_COPY_VI as COPY } from '../../api/copy/settings-copy-vi'
  import { splitErrorDetail } from '../../api/error-detail-split'
  import type { OutputDeviceDto, OutputMode } from '../../api/types'
  import { compatStore, currentOutputMode } from '../../stores/compat.svelte'
  import { asioCandidatesFor, outputChoiceStore, recommendMode } from '../../stores/output-choice.svelte'
  import { playerStore } from '../../stores/player.svelte'
  import EndpointVolumeSection from '../device-settings/EndpointVolumeSection.svelte'
  import Icon from '../ui/Icon.svelte'
  import InfoTip from '../ui/InfoTip.svelte'
  import TechDetails from '../ui/TechDetails.svelte'
  import AsioEndpointPairPicker from './AsioEndpointPairPicker.svelte'
  import AudioAdvancedSection from './AudioAdvancedSection.svelte'
  import OutputModeCards from './OutputModeCards.svelte'

  const DEFAULT_OPTION = ''
  let selectedEndpoint = $state<string>(DEFAULT_OPTION)
  let chosenDriver = $state<string | null>(null)
  let applyError = $state<string | null>(null)

  const currentMode = $derived(currentOutputMode(playerStore.backend, compatStore.effectiveBackend))
  const currentAsioDriver = $derived(playerStore.backend === 'asio' ? playerStore.deviceId : null)
  const currentAsioEndpoint = $derived(
    outputChoiceStore.asioDrivers.find((d) => d.id === currentAsioDriver)?.endpoint_id ?? null,
  )
  const currentEndpoint = $derived(
    playerStore.backend === 'asio' ? currentAsioEndpoint : (playerStore.deviceId ?? null),
  )
  const windowsDefaultId = $derived(
    playerStore.backend === 'asio' ? null : (playerStore.devices.find((d) => d.is_default)?.id ?? compatStore.effectiveDeviceId),
  )
  const endpointId = $derived(selectedEndpoint === DEFAULT_OPTION ? null : selectedEndpoint)
  const resolvedEndpointId = $derived(endpointId ?? windowsDefaultId)
  const resolvedEndpointName = $derived(
    outputChoiceStore.endpoints.find((e) => e.id === resolvedEndpointId)?.name ?? null,
  )
  const candidates = $derived(asioCandidatesFor(resolvedEndpointId, outputChoiceStore.asioDrivers))
  const driverOptions = $derived<OutputDeviceDto[]>(
    candidates.length === 1 ? candidates : outputChoiceStore.asioDrivers,
  )
  const asioDriver = $derived(chosenDriver ?? currentAsioDriver ?? candidates[0]?.id ?? driverOptions[0]?.id ?? null)
  const selectedMode = $derived<OutputMode | null>(endpointId === currentEndpoint ? currentMode : null)
  const recommended = $derived(recommendMode(resolvedEndpointId, outputChoiceStore.asioDrivers))
  const unpairedDriver = $derived(currentMode === 'asio' && currentAsioDriver && !currentAsioEndpoint ? currentAsioDriver : null)
  const errorParts = $derived(splitErrorDetail(applyError))
  const techLines = $derived.by(() => {
    const lines: string[] = []
    const drv = outputChoiceStore.asioDrivers.find((d) => d.id === asioDriver)
    if (drv) {
      lines.push(COPY.techDriver(drv.name))
      if (drv.dll_path) lines.push(COPY.techDriverFile(drv.dll_path))
    }
    if (resolvedEndpointId) lines.push(COPY.techEndpointId(resolvedEndpointId))
    return lines
  })

  function syncSelectionFromCurrent(): void {
    selectedEndpoint = (playerStore.backend === 'asio' ? currentAsioEndpoint : playerStore.deviceId) ?? DEFAULT_OPTION
    chosenDriver = null
  }

  async function reload(): Promise<void> {
    await outputChoiceStore.loadAll()
    syncSelectionFromCurrent()
  }

  async function handleSelect(mode: OutputMode): Promise<void> {
    applyError = null
    const result = await outputChoiceStore.applyMode(endpointId, mode, mode === 'asio' ? asioDriver : null)
    if (!result.ok) applyError = result.error ?? OUTPUT_MODE_UI_COPY_VI.applyFailed
    syncSelectionFromCurrent()
  }

  onMount(() => {
    void reload()
  })
</script>

<section class="settings-card" aria-labelledby="audio-device-title">
  <div class="field">
    <label id="audio-device-title" class="field-label" for="audio-device-select">
      {COPY.deviceLabel}
      <InfoTip text={COPY.deviceInfo} />
    </label>
    <div class="field-row">
      <select id="audio-device-select" bind:value={selectedEndpoint} disabled={outputChoiceStore.applying}>
        <option value={DEFAULT_OPTION}>{COPY.windowsDefault}</option>
        {#each outputChoiceStore.endpoints as ep (ep.id)}
          <option value={ep.id}>{ep.name}</option>
        {/each}
      </select>
      <button
        type="button"
        class="icon-btn"
        aria-label={COPY.refreshAria}
        disabled={outputChoiceStore.loading}
        onclick={() => void reload()}
      >
        <Icon name="refresh" size={15} />
      </button>
    </div>
    {#if outputChoiceStore.loadError}
      <div class="load-error" role="alert">
        <span>{COPY.loadFailed}</span>
        <button type="button" class="btn-secondary" onclick={() => void reload()}>{COMMON_COPY_VI.retry}</button>
        <TechDetails lines={splitErrorDetail(outputChoiceStore.loadError).messages} />
      </div>
    {/if}
  </div>

  <div class="field">
    <span class="field-label">
      {OUTPUT_MODE_UI_COPY_VI.sectionTitle}
      <InfoTip text={OUTPUT_MODE_UI_COPY_VI.sectionInfo} />
    </span>
    <OutputModeCards
      selected={selectedMode}
      {recommended}
      {currentMode}
      appliesToName={endpointId === null ? resolvedEndpointName : null}
      asioDrivers={driverOptions}
      {asioDriver}
      busy={outputChoiceStore.applying}
      onSelect={(mode) => void handleSelect(mode)}
      onDriverChange={(d) => (chosenDriver = d)}
    />
    {#if errorParts.messages.length > 0}
      <div class="apply-error" role="alert">
        <p>{OUTPUT_MODE_UI_COPY_VI.applyFailed}</p>
        <TechDetails lines={[...errorParts.messages, ...errorParts.details]} />
      </div>
    {/if}
    {#if unpairedDriver}
      <AsioEndpointPairPicker asioName={unpairedDriver} onPaired={() => void reload()} />
    {/if}
  </div>
</section>

<EndpointVolumeSection />

<AudioAdvancedSection />

{#if techLines.length > 0}
  <TechDetails lines={techLines} />
{/if}

<style>
  .settings-card {
    background: var(--bg-surface);
    border: 1px solid var(--border-hairline);
    border-radius: 6px;
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .field-label {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-family: var(--font-display);
    font-size: 14px;
    font-weight: 600;
    color: var(--text-primary);
  }
  .field-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  select {
    min-width: 280px;
    padding: 6px 8px;
    border-radius: 4px;
    border: 1px solid var(--border-hairline);
    background: var(--bg-chassis);
    color: var(--text-primary);
    font-size: 13px;
  }
  .icon-btn {
    display: inline-flex;
    padding: 6px;
    border-radius: 4px;
    border: 1px solid var(--border-hairline);
    background: var(--bg-elevated);
    color: var(--text-primary);
    cursor: pointer;
  }
  .load-error,
  .apply-error {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--badge-err-fg);
    font-size: 12.5px;
  }
  .apply-error p {
    margin: 0;
  }
  .btn-secondary {
    width: fit-content;
    border-radius: 4px;
    padding: 4px 10px;
    font-size: 12px;
    background: var(--bg-elevated);
    color: var(--text-primary);
    border: 1px solid var(--border-hairline);
    cursor: pointer;
  }
</style>
