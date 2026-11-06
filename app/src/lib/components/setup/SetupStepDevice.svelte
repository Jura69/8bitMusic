<script lang="ts">
  import { COMMON_COPY_VI } from '../../api/copy/common-copy-vi'
  import { SETTINGS_COPY_VI } from '../../api/copy/settings-copy-vi'
  import { SETUP_COPY_VI as COPY } from '../../api/copy/setup-copy-vi'
  import { outputChoiceStore } from '../../stores/output-choice.svelte'
  import { setupWizardStore } from '../../stores/setup-wizard.svelte'
  import Icon from '../ui/Icon.svelte'
  import InfoTip from '../ui/InfoTip.svelte'

  interface Props {
    onReload: () => void
  }

  let { onReload }: Props = $props()

  const options = $derived([
    { id: null as string | null, name: SETTINGS_COPY_VI.windowsDefault },
    ...outputChoiceStore.endpoints.map((e) => ({ id: e.id as string | null, name: e.name })),
  ])
</script>

<h2 id="setup-step-title" class="step-title">
  {COPY.deviceTitle}
  <InfoTip text={COPY.deviceInfo} placement="down" />
  <button
    type="button"
    class="icon-btn"
    aria-label={SETTINGS_COPY_VI.refreshAria}
    disabled={outputChoiceStore.loading}
    onclick={onReload}
  >
    <Icon name="refresh" size={15} />
  </button>
</h2>

{#if outputChoiceStore.loadError}
  <div class="step-error" role="alert">
    <p>{COPY.deviceLoadFailed}</p>
    <button type="button" class="btn-secondary" onclick={onReload}>{COMMON_COPY_VI.retry}</button>
  </div>
{:else if outputChoiceStore.endpoints.length === 0 && !outputChoiceStore.loading}
  <p class="step-note">{COPY.deviceNone}</p>
{/if}

<fieldset class="device-list" aria-labelledby="setup-step-title">
  {#each options as opt (opt.id ?? '')}
    <label class="device-option" class:device-checked={setupWizardStore.selectedEndpointId === opt.id}>
      <input
        type="radio"
        name="setup-device"
        checked={setupWizardStore.selectedEndpointId === opt.id}
        onchange={() => {
          setupWizardStore.selectedEndpointId = opt.id
          setupWizardStore.selectedDriver = null
        }}
      />
      <span>{opt.name}</span>
    </label>
  {/each}
</fieldset>

<style>
  .step-title {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    font-family: var(--font-display);
    font-size: 18px;
    color: var(--text-primary);
  }
  .icon-btn {
    display: inline-flex;
    margin-left: auto;
    padding: 6px;
    border-radius: 4px;
    border: 1px solid var(--border-hairline);
    background: var(--bg-elevated);
    color: var(--text-primary);
    cursor: pointer;
  }
  .step-error p,
  .step-note {
    margin: 0;
    font-size: 13px;
    color: var(--text-secondary);
  }
  .step-error p {
    color: var(--badge-err-fg);
  }
  .device-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    border: none;
  }
  .device-option {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 12px;
    border: 1px solid var(--border-hairline);
    border-radius: 6px;
    background: var(--bg-panel);
    font-size: 13.5px;
    color: var(--text-primary);
    cursor: pointer;
  }
  .device-checked {
    border-color: var(--accent-gold);
    background: var(--bg-elevated);
  }
  .btn-secondary {
    width: fit-content;
    margin-top: 6px;
    border-radius: 4px;
    padding: 5px 12px;
    font-size: 12.5px;
    background: var(--bg-elevated);
    color: var(--text-primary);
    border: 1px solid var(--border-hairline);
    cursor: pointer;
  }
</style>
