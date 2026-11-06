<script lang="ts">
  import { ENDPOINT_VOLUME_COPY_VI as COPY } from '../../api/copy/endpoint-volume-copy-vi'
  import { endpointVolumeStore } from '../../stores/endpoint-volume.svelte'
  import { pairNameLooksRelated } from '../../stores/output-choice.svelte'
  import InfoTip from '../ui/InfoTip.svelte'

  interface Props {
    asioName: string
    onPaired?: () => void
  }

  let { asioName, onPaired }: Props = $props()
  let open = $state(false)
  let selected = $state('')
  let saving = $state(false)
  let failed = $state(false)

  const selectedName = $derived(endpointVolumeStore.choices.find((c) => c.id === selected)?.name ?? null)
  const nameMismatch = $derived(selectedName !== null && !pairNameLooksRelated(asioName, selectedName))

  async function openPicker(): Promise<void> {
    await endpointVolumeStore.loadChoices()
    open = true
  }

  async function savePair(): Promise<void> {
    if (!selected || saving) return
    saving = true
    failed = false
    try {
      await endpointVolumeStore.link(asioName, selected)
      open = false
      onPaired?.()
    } catch {
      failed = true
    } finally {
      saving = false
    }
  }
</script>

<div class="pair">
  {#if !open}
    <button type="button" class="btn-secondary" onclick={() => void openPicker()}>
      {COPY.pairOpen}
    </button>
  {:else}
    <label class="pair-question" for="pair-select">
      {COPY.pairQuestion(asioName)}
      <InfoTip text={COPY.pairInfo} />
    </label>
    <div class="pair-row">
      <select id="pair-select" bind:value={selected} aria-label={COPY.pairSelectAria}>
        <option value="">{COPY.pairPlaceholder}</option>
        {#each endpointVolumeStore.choices as c (c.id)}
          <option value={c.id}>{c.name}</option>
        {/each}
      </select>
      <button type="button" class="btn-primary" disabled={!selected || saving} onclick={() => void savePair()}>
        {COPY.pairConfirm}
      </button>
    </div>
    {#if nameMismatch}
      <p class="pair-warn" role="note">{COPY.pairNameMismatch}</p>
    {/if}
    {#if failed}
      <p class="pair-warn" role="alert">{COPY.pairFailed}</p>
    {/if}
  {/if}
</div>

<style>
  .pair {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .pair-question {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 12.5px;
    color: var(--text-secondary);
  }
  .pair-row {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  select {
    min-width: 240px;
    padding: 5px 8px;
    border-radius: 4px;
    border: 1px solid var(--border-hairline);
    background: var(--bg-chassis);
    color: var(--text-primary);
  }
  .pair-warn {
    margin: 0;
    font-size: 12px;
    color: var(--badge-warn-fg);
  }
  .btn-primary,
  .btn-secondary {
    border-radius: 4px;
    padding: 5px 12px;
    font-size: 12.5px;
    cursor: pointer;
    width: fit-content;
  }
  .btn-primary {
    background: var(--accent-gold);
    color: #0b0d11;
    border: 1px solid var(--accent-gold);
    font-weight: 600;
  }
  .btn-primary:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
  .btn-secondary {
    background: var(--bg-elevated);
    color: var(--text-primary);
    border: 1px solid var(--border-hairline);
  }
</style>
