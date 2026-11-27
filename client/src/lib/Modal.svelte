<script lang="ts" module>
  /** The windows that are open, the last opened last: only that one hears the keys. A window opened from another (to make sure of a deletion) is in front of it. */
  const open: object[] = [];
</script>

<script lang="ts">
  import { onDestroy, type Snippet } from "svelte";

  import { regain } from "./focus";
  import Icon from "./Icon.svelte";

  let {
    title,
    wide = false,
    instead,
    onclose,
    children,
  }: {
    title: string;
    /** For content that is a grid, such as pictures to choose from. */
    wide?: boolean;
    /** Where the focus goes when the window is gone and what opened it went with it: what took its place. Asked once the page has followed what closed the window. */
    instead?: () => HTMLElement | null | undefined;
    onclose: () => void;
    children: Snippet;
  } = $props();

  let layer = $state<HTMLElement | undefined>();
  let dialog = $state<HTMLElement | undefined>();
  /** What had the focus when the window opened: it has it again when the window is gone. */
  const opener =
    document.activeElement instanceof HTMLElement &&
    document.activeElement !== document.body
      ? document.activeElement
      : null;

  // However the window is closed: by Escape, its cross, the scrim, or what was done in it.
  // After the page has followed (what opened the window may have been put in another's
  // place meanwhile), and only where the focus went with the window: what put it elsewhere
  // meant it to be there.
  const me = {};
  open.push(me);

  onDestroy(() => {
    open.splice(open.indexOf(me), 1);
    const other = instead;
    queueMicrotask(() => regain(opener, other?.()));
  });

  $effect(() => {
    // in the top layer, in front of everything on the page, wherever the window is opened
    // from: a stacking context around it (a sticky form) cannot put the rest of the page
    // over it. Shown before the focus goes in, which a hidden window would not take. Where
    // there are no popovers (an older browser, jsdom), the window stays where it is.
    if (layer && typeof layer.showPopover === "function") {
      layer.popover = "manual";
      layer.showPopover();
    }
    const autofocus = dialog?.querySelector<HTMLElement>("[data-autofocus]");
    (autofocus ?? dialog)?.focus();
  });

  function onkeydown(event: KeyboardEvent) {
    // a key that ends or gives up a conversion of the input method is not for the window, nor
    // one for a window in front of it
    if (event.isComposing || open.at(-1) !== me) {
      return;
    }
    if (event.key === "Escape") {
      event.preventDefault();
      onclose();
      return;
    }
    if (event.key !== "Tab" || !dialog) {
      return;
    }
    // what cannot take the focus now is no end of the round
    const focusables = dialog.querySelectorAll<HTMLElement>(
      "button:enabled, a[href], input:enabled, select:enabled, textarea:enabled",
    );
    if (focusables.length === 0) {
      return;
    }
    const first = focusables[0];
    const last = focusables[focusables.length - 1];
    const active = document.activeElement;
    if (!dialog.contains(active)) {
      // what had the focus is gone, or cannot be pressed any more: back into the window
      event.preventDefault();
      (event.shiftKey ? last : first).focus();
    } else if (event.shiftKey && (active === first || active === dialog)) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && active === last) {
      event.preventDefault();
      first.focus();
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="layer" bind:this={layer}>
  <button class="scrim" type="button" aria-label="閉じる" onclick={onclose}
  ></button>
  <div
    class="modal"
    class:wide
    role="dialog"
    aria-modal="true"
    aria-label={title}
    tabindex="-1"
    bind:this={dialog}
  >
    <div class="modal-head">
      <h2>{title}</h2>
      <button
        class="icon-btn"
        type="button"
        aria-label="閉じる"
        onclick={onclose}
      >
        <Icon name="x" />
      </button>
    </div>
    {@render children()}
  </div>
</div>

<style lang="sass">
  // Holds the scrim and the window in the top layer, and shows nothing of its own: what the
  // browser gives a popover (a frame, a background, its own colour of text) is taken off.
  // Until it is in the top layer it makes no box, and the two lie where it is.
  .layer
    display: contents
    inset: 0
    width: auto
    height: auto
    margin: 0
    padding: 0
    overflow: visible
    border: none
    background: none
    color: inherit

    &:popover-open
      display: block

  .scrim
    position: fixed
    inset: 0
    z-index: 20
    padding: 0
    border: none
    background: var(--c-scrim)
    cursor: default

  .modal
    position: fixed
    z-index: 21
    top: 50%
    left: 50%
    transform: translate(-50%, -50%)
    width: min(360px, calc(100vw - 32px))
    max-height: 80dvh
    overflow-y: auto
    padding: var(--sp-4)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-lg)
    background: var(--c-surface-raised)
    box-shadow: 0 8px 32px rgba(0, 0, 0, 0.25)

  .modal.wide
    width: min(720px, calc(100vw - 32px))

  .modal-head
    display: flex
    align-items: center
    justify-content: space-between
    margin-bottom: var(--sp-3)

    h2
      margin: 0
      font-size: var(--fs-xl)
      font-weight: 600
      line-height: 1.3
</style>
