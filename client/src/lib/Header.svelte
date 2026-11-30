<script lang="ts">
  import { holders } from "./hold";
  import Icon from "./Icon.svelte";
  import LabelTabs from "./LabelTabs.svelte";
  import RefineSettingsModal from "./RefineSettingsModal.svelte";
  import { shelf, toggleHold } from "./shelf.svelte";
  import ShortcutsModal from "./ShortcutsModal.svelte";
  import ThemeModal from "./ThemeModal.svelte";

  let {
    onshortcuts,
    onrefmods,
  }: { onshortcuts?: () => void; onrefmods?: () => void } = $props();

  let menuOpen = $state(false);
  let themeOpen = $state(false);
  let refineSettingsOpen = $state(false);
  let localShortcutsOpen = $state(false);
  let menuButton = $state<HTMLButtonElement | undefined>();
  let holdButton = $state<HTMLButtonElement | undefined>();
  const hasUpscalePresets = $derived(
    (shelf.info?.upscale_presets?.length ?? 0) > 0,
  );
  /** The queue is being held or let go: the answer has not come. */
  let toggling = $state(false);
  /** Why the queue was not held, or not let go. */
  let holdProblem = $state<string | null>(null);
  const held = $derived(shelf.hold?.held ?? false);
  /** Who holds the queue, what for, and until when: read anew with each reading of where it stands. */
  const holding = $derived(
    shelf.hold ? holders(shelf.hold, Date.now() / 1000) : [],
  );

  /** Holds the queue, or lets it go. Answers whether that was done. */
  async function toggle(): Promise<boolean> {
    if (toggling) {
      return false;
    }
    const resuming = held;
    toggling = true;
    holdProblem = null;
    try {
      await toggleHold();
      return true;
    } catch (error) {
      const reason = error instanceof Error ? error.message : String(error);
      holdProblem = `${resuming ? "再開できませんでした" : "待たせられませんでした"}: ${reason}`;
      return false;
    } finally {
      toggling = false;
    }
  }

  /** 再開 of the notice: the notice goes with it, and the focus to the button of the header. */
  async function resumeHere() {
    if (await toggle()) {
      holdButton?.focus();
    }
  }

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

  function openRefineSettings() {
    closeMenu();
    refineSettingsOpen = true;
  }

  function closeRefineSettings() {
    refineSettingsOpen = false;
  }

  function openShortcuts() {
    closeMenu();
    if (onshortcuts) {
      onshortcuts();
    } else {
      localShortcutsOpen = true;
    }
  }

  function openRefmods() {
    closeMenu();
    onrefmods?.();
  }

  function closeShortcuts() {
    localShortcutsOpen = false;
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
  {#if shelf.hold}
    <button
      class="icon-btn hold-toggle"
      type="button"
      aria-label={held ? "再開" : "待たせる"}
      title={held ? "列を再開する" : "列を待たせる"}
      bind:this={holdButton}
      onclick={toggle}
    >
      <Icon name={held ? "play" : "pause"} />
    </button>
  {/if}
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
        {#if shelf.refmodsAvailable && onrefmods}
          <button class="menu-item" type="button" onclick={openRefmods}>
            RefMod 管理
          </button>
        {/if}
        <button class="menu-item" type="button" onclick={openTheme}>
          テーマ設定
        </button>
        {#if hasUpscalePresets}
          <button class="menu-item" type="button" onclick={openRefineSettings}>
            清書設定
          </button>
        {/if}
        <button class="menu-item" type="button" onclick={openShortcuts}>
          キーボード操作
        </button>
      </nav>
    {/if}
  </div>
</header>

{#if shelf.hold?.held}
  <section class="hold-notice" aria-label="列の待たせ">
    <p class="hold-text">
      <span class="hold-title"><Icon name="pause" />列を待たせています</span>
      {#each holding as one (one.by)}
        <span>{one.by}「{one.reason}」{one.until}</span>
      {/each}
      {#if shelf.hold.making > 0}
        <span class="hold-making">今の 1 本は最後まで作ります</span>
      {/if}
    </p>
    <button class="btn" type="button" onclick={resumeHere}>再開</button>
  </section>
{/if}
{#if holdProblem}
  <p class="hold-notice hold-problem" role="alert">
    <Icon name="alert-triangle" />
    <span class="hold-text">{holdProblem}</span>
  </p>
{/if}

{#if themeOpen}
  <ThemeModal onclose={closeTheme} />
{/if}

{#if refineSettingsOpen}
  <RefineSettingsModal onclose={closeRefineSettings} />
{/if}

{#if localShortcutsOpen}
  <ShortcutsModal onclose={closeShortcuts} />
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

  .hold-toggle
    flex-shrink: 0

  // The queue is held: one line under the header, of its colour, whichever tab is open.
  .hold-notice
    display: flex
    align-items: center
    gap: var(--sp-2)
    min-height: var(--subheader-h)
    margin: 0
    padding: var(--sp-1) var(--sp-3)
    background: var(--c-wash-base)
    border-bottom: 1px solid var(--c-border)
    font-size: var(--fs-sm)
    color: var(--c-on-surface)

  .hold-notice > :global(svg)
    flex-shrink: 0

  .hold-text
    flex: 1
    min-width: 0
    display: flex
    flex-wrap: wrap
    column-gap: var(--sp-3)
    margin: 0
    overflow-wrap: anywhere

  .hold-title
    display: inline-flex
    align-items: center
    gap: var(--sp-1)
    font-weight: 500

  .hold-making
    color: var(--c-muted)

  .hold-notice > .btn
    flex-shrink: 0
    padding: 6px 14px

  .hold-problem
    color: var(--c-danger)
    background: var(--c-danger-subtle)
</style>
