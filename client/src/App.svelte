<script lang="ts">
  import Header from "./lib/Header.svelte";
  import NavRail from "./lib/NavRail.svelte";
  import { initRouter } from "./lib/router.svelte";
  import SettingsModal from "./lib/SettingsModal.svelte";
  import ShortcutsModal from "./lib/ShortcutsModal.svelte";
  import ThemeModal from "./lib/ThemeModal.svelte";
  import type { ListView } from "./lib/workbench";
  import Home from "./pages/Home.svelte";

  let shortcutsOpen = $state(false);
  let themeOpen = $state(false);
  let settingsOpen = $state(false);
  let catalogOpen = $state(false);
  let refmodLibraryOpen = $state(false);
  let home = $state<Home | undefined>();

  $effect(() => initRouter());

  function onSelectView(view: ListView) {
    home?.selectViewFromRail(view);
  }

  function onCreate() {
    home?.openCreateFromRail();
  }
</script>

<svelte:head>
  <title>video-desk</title>
</svelte:head>

<div class="app-shell">
  <NavRail
    onselectview={onSelectView}
    oncreate={onCreate}
    oncatalog={() => (catalogOpen = true)}
    onrefmods={() => (refmodLibraryOpen = true)}
    ontheme={() => (themeOpen = true)}
    onsettings={() => (settingsOpen = true)}
  />

  <div class="app-main">
    <Header />
    <main>
      <Home
        bind:this={home}
        {shortcutsOpen}
        ontoggleshortcuts={() => (shortcutsOpen = !shortcutsOpen)}
        {catalogOpen}
        onopencatalog={() => (catalogOpen = true)}
        onclosecatalog={() => (catalogOpen = false)}
        {refmodLibraryOpen}
        onopenrefmodlibrary={() => (refmodLibraryOpen = true)}
        oncloserefmodlibrary={() => (refmodLibraryOpen = false)}
      />
    </main>
  </div>
</div>

{#if themeOpen}
  <ThemeModal onclose={() => (themeOpen = false)} />
{/if}

{#if settingsOpen}
  <SettingsModal onclose={() => (settingsOpen = false)} />
{/if}

{#if shortcutsOpen}
  <ShortcutsModal onclose={() => (shortcutsOpen = false)} />
{/if}

<style lang="sass">
  .app-shell
    display: flex
    align-items: stretch
    min-height: 100dvh
    min-width: 0

  .app-main
    display: flex
    flex-direction: column
    flex: 1 1 0
    min-width: 0

  main
    flex: 1 1 0
    min-width: 0
</style>
