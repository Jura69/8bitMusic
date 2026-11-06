<script lang="ts">
  import type { Snippet } from 'svelte'
  import { COMMON_COPY_VI } from '../../api/copy/common-copy-vi'

  interface Props {
    lines?: readonly string[]
    children?: Snippet
    summary?: string
  }

  let { lines = [], children, summary = COMMON_COPY_VI.techDetails }: Props = $props()
</script>

<details class="tech-details">
  <summary>{summary}</summary>
  <div class="tech-body">
    {#if children}
      {@render children()}
    {/if}
    {#each lines as line, idx (idx)}
      <code class="tech-line">{line}</code>
    {/each}
  </div>
</details>

<style>
  .tech-details {
    font-size: 12px;
    color: var(--text-muted);
  }

  .tech-details summary {
    cursor: pointer;
    user-select: none;
    width: fit-content;
  }

  .tech-details summary:focus-visible {
    outline: 2px solid var(--accent-gold);
    outline-offset: 2px;
  }

  .tech-body {
    display: flex;
    flex-direction: column;
    gap: 3px;
    margin-top: 6px;
    padding: 6px 8px;
    border: 1px solid var(--border-hairline);
    border-radius: 4px;
    background: var(--bg-chassis);
  }

  .tech-line {
    font-family: var(--font-mono);
    font-size: 11.5px;
    color: var(--text-secondary);
    word-break: break-all;
  }
</style>
