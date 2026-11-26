<script lang="ts" module>
  export interface MenuItem {
    text: string;
    /** Why the item cannot be chosen. */
    note?: string;
    disabled?: boolean;
    onselect: () => void;
  }

  /** An item, or a line that parts the items before it from those after it: nothing to press. */
  export type MenuEntry = MenuItem | { separator: true };
</script>

<script lang="ts">
  import { menuPlace } from "./labels";

  let {
    label,
    x,
    y,
    items,
    onclose,
  }: {
    /** What the menu is about, for assistive technology. */
    label: string;
    /** Where its top left corner is asked for, in the window. */
    x: number;
    y: number;
    items: MenuEntry[];
    onclose: () => void;
  } = $props();

  let menu = $state<HTMLElement | undefined>();
  let place = $state<{ left: number; top: number } | null>(null);

  function entries(): HTMLElement[] {
    return Array.from(
      menu?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? [],
    );
  }

  $effect(() => {
    if (!menu) {
      return;
    }
    const rect = menu.getBoundingClientRect();
    place = menuPlace(
      { x, y },
      { width: rect.width, height: rect.height },
      {
        width: document.documentElement.clientWidth,
        height: window.innerHeight,
      },
    );
    entries()[0]?.focus();
  });

  function choose(item: MenuItem) {
    if (!item.disabled) {
      onclose();
      item.onselect();
    }
  }

  function onkeydown(event: KeyboardEvent) {
    const all = entries();
    const at = all.indexOf(document.activeElement as HTMLElement);
    const to: Record<string, number> = {
      ArrowDown: (at + 1) % all.length,
      ArrowUp: (at + all.length - 1) % all.length,
      Home: 0,
      End: all.length - 1,
    };
    if (event.key === "Escape" || event.key === "Tab") {
      event.preventDefault();
      onclose();
    } else if (event.key in to) {
      event.preventDefault();
      all[to[event.key]]?.focus();
    }
  }
</script>

<button
  class="menu-overlay"
  type="button"
  tabindex="-1"
  aria-label="メニューを閉じる"
  onclick={onclose}
  oncontextmenu={(event) => {
    event.preventDefault();
    onclose();
  }}
></button>
<div
  class="menu"
  role="menu"
  aria-label={label}
  tabindex="-1"
  style:left={`${place?.left ?? x}px`}
  style:top={`${place?.top ?? y}px`}
  bind:this={menu}
  {onkeydown}
>
  {#each items as item, at ("separator" in item ? `line-${at}` : item.text)}
    {#if "separator" in item}
      <div class="line" role="separator"></div>
    {:else}
      <button
        class="menu-item"
        type="button"
        role="menuitem"
        aria-disabled={item.disabled ? "true" : undefined}
        onclick={() => choose(item)}
      >
        {item.text}
        {#if item.note}
          <span class="note">{item.note}</span>
        {/if}
      </button>
    {/if}
  {/each}
</div>

<style lang="sass">
  // as wide as its longest item, so that it is moved into the window before its items wrap
  .menu
    position: fixed
    width: max-content
    max-width: calc(100vw - 16px)

  // a line across the menu, with room above and below it that presses nothing
  .line
    flex-shrink: 0
    margin: var(--sp-2) 0
    border-top: 1px solid var(--c-border)

  .note
    display: block
    font-size: var(--fs-xs)
    font-weight: 400
</style>
