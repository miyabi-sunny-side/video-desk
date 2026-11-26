<script lang="ts">
  import Icon from "./Icon.svelte";
  import LabelTabs from "./LabelTabs.svelte";
  import ThemeModal from "./ThemeModal.svelte";

  let menuOpen = $state(false);
  let themeOpen = $state(false);
  let menuButton = $state<HTMLButtonElement | undefined>();

  function closeMenu() {
    menuOpen = false;
    menuButton?.focus();
  }

  /** The menu closes first: the window of the theme gives the focus back to the menu button. */
  function openTheme() {
    closeMenu();
    themeOpen = true;
  }

  function closeTheme() {
    themeOpen = false;
  }

  function onkeydown(event: KeyboardEvent) {
    if (menuOpen && event.key === "Escape") {
      event.preventDefault();
      closeMenu();
    }
  }
</script>

<svelte:window {onkeydown} />

<header>
  <a class="title" href="/">video-desk</a>
  <LabelTabs />
  <div class="menu-wrapper">
    <button
      class="icon-btn"
      type="button"
      aria-label="メニュー"
      aria-expanded={menuOpen}
      bind:this={menuButton}
      onclick={() => (menuOpen = !menuOpen)}
    >
      <Icon name="menu" />
    </button>
    {#if menuOpen}
      <button
        class="menu-overlay"
        type="button"
        tabindex="-1"
        aria-label="メニューを閉じる"
        onclick={closeMenu}
      ></button>
      <nav class="menu">
        <button class="menu-item" type="button" onclick={openTheme}>
          テーマ設定
        </button>
      </nav>
    {/if}
  </div>
</header>

{#if themeOpen}
  <ThemeModal onclose={closeTheme} />
{/if}

<style lang="sass">
  header
    position: sticky
    top: 0
    z-index: 10
    display: flex
    align-items: center
    gap: var(--sp-2)
    height: var(--header-h)
    padding: 0 var(--sp-3)
    background: var(--c-wash-base)
    border-bottom: 1px solid var(--c-border)

  .title
    flex-shrink: 0
    font-size: var(--fs-md)
    font-weight: 500
    color: var(--c-on-surface)
    text-decoration: none

  // On a narrow window the row belongs to the tabs.
  @media (max-width: 479px)
    .title
      display: none

  .menu-wrapper
    position: relative
    flex-shrink: 0
    display: flex
    align-items: center
    align-self: stretch

  .menu
    position: absolute
    top: 100%
    right: 0
</style>
