<script lang="ts">
  import Header from "./lib/Header.svelte";
  import { initRouter } from "./lib/router.svelte";
  import ShortcutsModal from "./lib/ShortcutsModal.svelte";
  import Home from "./pages/Home.svelte";

  let shortcutsOpen = $state(false);
  let refmodLibraryOpen = $state(false);

  $effect(() => initRouter());
</script>

<svelte:head>
  <title>video-desk</title>
</svelte:head>

<Header
  onshortcuts={() => (shortcutsOpen = true)}
  onrefmods={() => (refmodLibraryOpen = true)}
/>

<main>
  <Home
    {shortcutsOpen}
    ontoggleshortcuts={() => (shortcutsOpen = !shortcutsOpen)}
    {refmodLibraryOpen}
    onopenrefmodlibrary={() => (refmodLibraryOpen = true)}
    oncloserefmodlibrary={() => (refmodLibraryOpen = false)}
  />
</main>

{#if shortcutsOpen}
  <ShortcutsModal onclose={() => (shortcutsOpen = false)} />
{/if}
