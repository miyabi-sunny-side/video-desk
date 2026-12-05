<script lang="ts">
  import { holders } from "./hold";
  import Icon from "./Icon.svelte";
  import LabelTabs from "./LabelTabs.svelte";
  import { shelf, toggleHold } from "./shelf.svelte";

  let holdButton = $state<HTMLButtonElement | undefined>();
  /** The queue is being held or let go: the answer has not come. */
  let toggling = $state(false);
  /** Why the queue was not held, or not let go. */
  let holdProblem = $state<string | null>(null);
  const held = $derived(shelf.hold?.held ?? false);
  const collapsed = $derived(shelf.shelfCollapsed);
  const makingCount = $derived(shelf.nav.makingCount);
  /** Who holds the queue, what for, and until when: read anew with each reading of where it stands. */
  const holding = $derived(
    shelf.hold ? holders(shelf.hold, Date.now() / 1000) : [],
  );

  function toggleShelf() {
    const next = !shelf.shelfCollapsed;
    shelf.shelfCollapsed = next;
    if (next) {
      window.scrollTo(0, 0);
    }
  }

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
</script>

<header>
  <button
    class="icon-btn shelf-toggle"
    class:active={collapsed}
    type="button"
    aria-expanded={!collapsed}
    aria-label={collapsed ? "左カラムを開く" : "左カラムをたたむ"}
    title={collapsed ? "左カラムを開く" : "左カラムをたたんで右を広く使う"}
    onclick={toggleShelf}
  >
    <Icon name={collapsed ? "panel-left-open" : "panel-left-close"} />
  </button>

  <span class="bar-sep" aria-hidden="true"></span>

  <LabelTabs />

  <div class="bar-right">
    {#if makingCount > 0}
      <span class="making-pill" role="status">
        <span class="making-dot" aria-hidden="true"></span>
        <span>生成中 {makingCount} 件</span>
      </span>
    {/if}
    {#if shelf.hold}
      <button
        class="icon-btn hold-toggle"
        class:held
        type="button"
        aria-label={held ? "再開" : "待たせる"}
        title={held ? "列を再開する" : "列を待たせる"}
        bind:this={holdButton}
        onclick={toggle}
      >
        <Icon name={held ? "play" : "pause"} />
      </button>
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
    <button class="btn primary resume-btn" type="button" onclick={resumeHere}>
      再開
    </button>
  </section>
{/if}
{#if holdProblem}
  <p class="hold-notice hold-problem" role="alert">
    <Icon name="alert-triangle" />
    <span class="hold-text">{holdProblem}</span>
  </p>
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
    padding: 0 var(--sp-3) 0 var(--sp-2)
    background: var(--c-wash-base)
    border-bottom: 1px solid var(--c-border)

  .shelf-toggle
    flex-shrink: 0
    width: 30px
    height: 30px
    border: 1px solid var(--c-border)
    background: var(--c-surface-raised)
    color: var(--c-muted)

    &:hover:not(:disabled)
      color: var(--c-on-surface)
      background: var(--c-hover-1)

    &.active
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)
      color: var(--c-accent-ink)

  .bar-sep
    width: 1px
    height: 20px
    background: var(--c-border)
    flex-shrink: 0

  .bar-right
    display: flex
    align-items: center
    gap: var(--sp-2)
    flex-shrink: 0
    margin-left: auto

  .making-pill
    display: inline-flex
    align-items: center
    gap: 6px
    height: 28px
    padding: 0 10px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    background: var(--c-surface-raised)
    color: var(--c-accent-ink)
    font-size: var(--fs-xs)
    font-weight: 500
    font-variant-numeric: tabular-nums
    white-space: nowrap

  .making-dot
    width: 7px
    height: 7px
    border-radius: var(--radius-full)
    background: var(--c-accent)

  .hold-toggle
    flex-shrink: 0
    width: 30px
    height: 30px
    border: 1px solid var(--c-border)
    background: var(--c-surface-raised)
    color: var(--c-muted)

    &:hover:not(:disabled)
      color: var(--c-on-surface)
      background: var(--c-hover-1)

    &.held
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)
      color: var(--c-accent-ink)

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

  .resume-btn
    flex-shrink: 0
    padding: 5px 12px
    font-size: var(--fs-sm)

  .hold-problem
    color: var(--c-danger)
    background: var(--c-danger-subtle)
</style>
