<script lang="ts">
  import { SETTINGS_COPY_VI } from '../../api/copy/settings-copy-vi'
  import { setupWizardStore } from '../../stores/setup-wizard.svelte'
  import { uiPrefsStore, type SettingsTab } from '../../stores/ui-prefs.svelte'
  import AudioSettingsTab from './AudioSettingsTab.svelte'
  import LibrarySettingsTab from './LibrarySettingsTab.svelte'

  const tabs: { id: SettingsTab; label: string }[] = [
    { id: 'audio', label: SETTINGS_COPY_VI.tabAudio },
    { id: 'library', label: SETTINGS_COPY_VI.tabLibrary },
  ]
  const tabButtons: HTMLButtonElement[] = []

  function selectTab(index: number): void {
    const next = tabs[(index + tabs.length) % tabs.length]
    uiPrefsStore.settingsTab = next.id
    tabButtons[tabs.indexOf(next)]?.focus()
  }

  function handleTabKeydown(e: KeyboardEvent): void {
    const current = tabs.findIndex((t) => t.id === uiPrefsStore.settingsTab)
    if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
      e.preventDefault()
      e.stopPropagation()
      selectTab(current + (e.key === 'ArrowRight' ? 1 : -1))
    } else if (e.key === 'Home' || e.key === 'End') {
      e.preventDefault()
      e.stopPropagation()
      selectTab(e.key === 'Home' ? 0 : tabs.length - 1)
    }
  }
</script>

<section class="settings-view" aria-labelledby="settings-title">
  <header class="settings-header">
    <h1 id="settings-title">{SETTINGS_COPY_VI.pageTitle}</h1>
    <button type="button" class="rerun-btn" onclick={() => setupWizardStore.start()}>
      {SETTINGS_COPY_VI.rerunSetup}
    </button>
  </header>

  <div class="settings-tabs" role="tablist" aria-label={SETTINGS_COPY_VI.tabsAria} tabindex="-1" onkeydown={handleTabKeydown}>
    {#each tabs as tab, idx (tab.id)}
      <button
        bind:this={tabButtons[idx]}
        type="button"
        role="tab"
        id={`settings-tab-${tab.id}`}
        class="settings-tab"
        aria-selected={uiPrefsStore.settingsTab === tab.id}
        aria-controls={`settings-panel-${tab.id}`}
        tabindex={uiPrefsStore.settingsTab === tab.id ? 0 : -1}
        onclick={() => (uiPrefsStore.settingsTab = tab.id)}
      >
        {tab.label}
      </button>
    {/each}
  </div>

  <div
    class="settings-panel"
    role="tabpanel"
    id={`settings-panel-${uiPrefsStore.settingsTab}`}
    aria-labelledby={`settings-tab-${uiPrefsStore.settingsTab}`}
  >
    {#if uiPrefsStore.settingsTab === 'audio'}
      <AudioSettingsTab />
    {:else}
      <LibrarySettingsTab />
    {/if}
  </div>
</section>

<style>
  .settings-view {
    padding: 18px 22px;
    overflow-y: auto;
    height: 100%;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .settings-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  .rerun-btn {
    border-radius: 4px;
    padding: 6px 12px;
    font-size: 12.5px;
    background: var(--bg-elevated);
    color: var(--text-primary);
    border: 1px solid var(--border-hairline);
    cursor: pointer;
  }
  .rerun-btn:focus-visible {
    outline: 2px solid var(--accent-gold);
    outline-offset: 2px;
  }
  .settings-header h1 {
    margin: 0;
    font-family: var(--font-display);
    font-size: 20px;
    color: var(--text-primary);
  }
  .settings-tabs {
    display: flex;
    gap: 4px;
    border-bottom: 1px solid var(--border-hairline);
  }
  .settings-tab {
    padding: 8px 14px;
    border: none;
    border-bottom: 2px solid transparent;
    background: transparent;
    color: var(--text-secondary);
    font-size: 13.5px;
    cursor: pointer;
  }
  .settings-tab[aria-selected='true'] {
    color: var(--accent-gold);
    border-bottom-color: var(--accent-gold);
    font-weight: 600;
  }
  .settings-tab:focus-visible {
    outline: 2px solid var(--accent-gold);
    outline-offset: -2px;
  }
  .settings-panel {
    display: flex;
    flex-direction: column;
    gap: 18px;
  }
</style>
