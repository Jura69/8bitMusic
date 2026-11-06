<script lang="ts">
  import { SETUP_COPY_VI as COPY } from '../../api/copy/setup-copy-vi'
  import { splitErrorDetail } from '../../api/error-detail-split'
  import type { OutputDeviceDto, OutputMode } from '../../api/types'
  import { outputChoiceStore } from '../../stores/output-choice.svelte'
  import { setupWizardStore } from '../../stores/setup-wizard.svelte'
  import OutputModeCards from '../settings/OutputModeCards.svelte'
  import TechDetails from '../ui/TechDetails.svelte'

  interface Props {
    deviceName: string
    recommended: OutputMode
    currentMode: OutputMode | null
    appliesToName: string | null
    driverOptions: readonly OutputDeviceDto[]
    asioDriver: string | null
  }

  let { deviceName, recommended, currentMode, appliesToName, driverOptions, asioDriver }: Props = $props()
  const errorParts = $derived(splitErrorDetail(setupWizardStore.applyError))
</script>

<h2 id="setup-step-title" class="step-title">{COPY.modeTitle(deviceName)}</h2>
<p class="step-note">{COPY.modeSubtitle}</p>

<OutputModeCards
  selected={setupWizardStore.selectedMode}
  {recommended}
  {currentMode}
  {appliesToName}
  asioDrivers={driverOptions}
  {asioDriver}
  busy={outputChoiceStore.applying}
  onSelect={(mode) => (setupWizardStore.selectedMode = mode)}
  onDriverChange={(d) => (setupWizardStore.selectedDriver = d)}
/>

{#if setupWizardStore.applyError !== null}
  <div class="step-error" role="alert">
    <p>{errorParts.messages[0] ?? COPY.modeApplyFailed}</p>
    {#if errorParts.messages.length > 1 || errorParts.details.length > 0}
      <TechDetails lines={[...errorParts.messages.slice(1), ...errorParts.details]} />
    {/if}
  </div>
{/if}

<style>
  .step-title {
    margin: 0;
    font-family: var(--font-display);
    font-size: 18px;
    color: var(--text-primary);
  }
  .step-note {
    margin: 0;
    font-size: 13px;
    color: var(--text-secondary);
  }
  .step-error p {
    margin: 0;
    font-size: 13px;
    color: var(--badge-err-fg);
  }
</style>
