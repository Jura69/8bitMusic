<script lang="ts">
  import EndpointVolumeSection from './device-settings/EndpointVolumeSection.svelte'
  import ExclusiveOutputSection from './device-settings/ExclusiveOutputSection.svelte'
  import LibraryFoldersSection from './device-settings/LibraryFoldersSection.svelte'
</script>

<section class="settings-view" aria-label="Cài đặt Thư viện và Thiết bị Đầu ra">
  <ExclusiveOutputSection />
  <EndpointVolumeSection />
  <LibraryFoldersSection />
</section>

<style>
  .settings-view {
    padding: 18px 22px;
    overflow-y: auto;
    height: 100%;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }
</style>
