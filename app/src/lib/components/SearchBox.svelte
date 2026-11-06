<script lang="ts">
  import { SHELL_COPY_VI } from '../api/copy/player-copy-vi'
  import { libraryStore } from '../stores/library.svelte'
  import Icon from './ui/Icon.svelte'

  interface Props {
    inputEl?: HTMLInputElement | null
  }

  let { inputEl = $bindable(null) }: Props = $props()

  function handleInput(e: Event): void {
    const target = e.currentTarget as HTMLInputElement
    libraryStore.setSearchQuery(target.value)
  }

  function clearSearch(): void {
    libraryStore.setSearchQuery('')
    inputEl?.focus()
  }
</script>

<div class="search-box">
  <span class="search-icon" aria-hidden="true">⌕</span>
  <input
    bind:this={inputEl}
    type="search"
    class="search-input"
    placeholder={SHELL_COPY_VI.searchPlaceholder}
    value={libraryStore.searchQuery}
    oninput={handleInput}
    aria-label={SHELL_COPY_VI.searchAria}
    aria-keyshortcuts="Control+F"
  />
  {#if libraryStore.searchQuery}
    <button
      type="button"
      class="search-clear"
      onclick={clearSearch}
      aria-label={SHELL_COPY_VI.searchClearAria}
    >
      <Icon name="close" size={13} />
    </button>
  {/if}
</div>

<style>
  .search-box {
    position: relative;
    display: flex;
    align-items: center;
    width: 340px;
    max-width: 100%;
  }

  .search-icon {
    position: absolute;
    left: 10px;
    color: var(--text-muted);
    font-size: 15px;
    pointer-events: none;
  }

  .search-input {
    width: 100%;
    padding: 6px 30px 6px 30px;
    background: var(--bg-elevated);
    color: var(--text-primary);
    border: 1px solid var(--border-hairline);
    border-radius: 4px;
    font-size: 13.5px;
    font-family: var(--font-sans);
  }

  .search-input:focus-visible {
    outline: 2px solid var(--accent-gold);
    outline-offset: 1px;
  }

  .search-clear {
    position: absolute;
    right: 6px;
    background: transparent;
    border: none;
    color: var(--text-secondary);
    cursor: pointer;
    padding: 2px 6px;
    font-size: 12px;
  }
</style>
