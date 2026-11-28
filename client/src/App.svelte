<script lang="ts">
  import Header from "./lib/Header.svelte";
  import { initRouter } from "./lib/router.svelte";
  import Home from "./pages/Home.svelte";

  $effect(() => initRouter());
</script>

<svelte:head>
  <title>video-desk</title>
</svelte:head>

<Header />

<main>
  <Home />
</main>
