<script lang="ts">
  import { SHELL_COPY_VI } from '../../api/copy/player-copy-vi'
  import { activeDeviceName } from '../../api/app-nav-logic'
  import { compatStore, formatDeviceBadge } from '../../stores/compat.svelte'
  import { libraryStore } from '../../stores/library.svelte'
  import { playerStore } from '../../stores/player.svelte'
  import { uiPrefsStore, type SettingsTab } from '../../stores/ui-prefs.svelte'
  import SearchBox from '../SearchBox.svelte'
  import Icon from '../ui/Icon.svelte'

  interface Props {
    searchInputEl?: HTMLInputElement | null
  }

  let { searchInputEl = $bindable(null) }: Props = $props()

  const badge = $derived(
    formatDeviceBadge(
      activeDeviceName(playerStore.devices, playerStore.deviceId),
      playerStore.backend,
      compatStore.effectiveBackend,
    ),
  )

  function openSettings(tab: SettingsTab): void {
    uiPrefsStore.settingsTab = tab
    libraryStore.activeView = 'settings'
  }
</script>

<header class="topbar">
  <span class="brand-mark">{SHELL_COPY_VI.appName}</span>

  <SearchBox bind:inputEl={searchInputEl} />

  <div class="topbar-status">
    <button
      type="button"
      class="device-badge"
      class:device-badge-shared={badge.isShared}
      aria-label={badge.ariaLabel}
      onclick={() => openSettings('audio')}
    >
      <span class="device-dot" aria-hidden="true">●</span>
      <span class="device-name">{badge.deviceText}</span>
      <span class="device-sep" aria-hidden="true">·</span>
      <span>{badge.modeText}</span>
    </button>
    <button
      type="button"
      class="settings-btn"
      class:settings-active={libraryStore.activeView === 'settings'}
      aria-label={SHELL_COPY_VI.settingsAria}
      onclick={() => openSettings(uiPrefsStore.settingsTab)}
    >
      <Icon name="settings" size={18} />
    </button>
  </div>
</header>

<style>
  .topbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 8px 18px;
    background: var(--bg-panel);
    border-bottom: 1px solid var(--border-hairline);
    height: 50px;
  }
  .brand-mark {
    font-family: var(--font-display);
    font-size: 17px;
    font-weight: 700;
    color: var(--text-primary);
  }
  .topbar-status {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .device-badge {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 280px;
    padding: 4px 10px;
    border-radius: 4px;
    border: 1px solid var(--border-hairline);
    background: var(--bg-surface);
    color: var(--text-secondary);
    font-size: 12px;
    cursor: pointer;
  }
  .device-badge:hover {
    color: var(--text-primary);
  }
  .device-dot {
    color: var(--badge-bp-fg);
    font-size: 10px;
  }
  .device-badge-shared {
    color: var(--badge-warn-fg);
    background: var(--badge-warn-bg);
    border-color: rgba(251, 191, 36, 0.45);
  }
  .device-badge-shared .device-dot {
    color: var(--badge-warn-fg);
  }
  .device-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .device-sep {
    color: var(--text-muted);
  }
  .settings-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border-radius: 4px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-secondary);
    cursor: pointer;
  }
  .settings-btn:hover,
  .settings-active {
    color: var(--accent-gold);
    background: var(--bg-surface);
  }
  .device-badge:focus-visible,
  .settings-btn:focus-visible {
    outline: 2px solid var(--accent-gold);
    outline-offset: 2px;
  }
</style>
