<script lang="ts">
  import { tick } from "svelte";

  import type { Info } from "./api";
  import Icon from "./Icon.svelte";
  import { gapAt, landing, stepped } from "./order";
  import { reordered, shownRows, tidied } from "./steps";
  import { imageUrls, images, pickThumb, refsRoom, type Draft } from "./view";

  let {
    draft = $bindable(),
    info,
    first = $bindable(),
    onchoose,
    onfiles,
    onurls,
    onclear,
    onkeydown,
  }: {
    /** The form: its words and reference pictures are the first row, its steps the rows after it. */
    draft: Draft;
    info: Info;
    /** Where the words of the first row are written. */
    first?: HTMLTextAreaElement;
    /** The user wants to add reference pictures to row `row` (from 0). */
    onchoose: (row: number) => void;
    /** Pictures were dropped onto row `row`, or pasted onto its button. */
    onfiles: (row: number, files: File[]) => void;
    /** Remote image or depot URLs were dropped onto row `row`, or pasted onto its button. */
    onurls?: (row: number, urls: string[]) => void;
    /** Takes reference picture `n` of row `row` off. */
    onclear: (row: number, n: number) => void;
    onkeydown: (event: KeyboardEvent) => void;
  } = $props();

  const rows = $derived(shownRows(draft, info.max_steps));
  /** How many rows the form holds: the empty one at the end, where it is only shown, is not one. */
  const held = $derived(1 + draft.steps.length);
  let box = $state<HTMLElement | undefined>();

  /** What row `row` is called on the page. */
  const named = (row: number) => `${row + 1} 行目`;

  function placeholder(row: number): string {
    const one = "（1 行に 1 つずつ）";
    if (row > 0) {
      return `次にどう変えますか${one}`;
    }
    return draft.first
      ? `絵をどう変えますか${one}`
      : `どんな絵にしますか${one}`;
  }

  /** Writes the words of row `row`: the empty row at the end becomes one of the form. */
  function write(row: number, words: string) {
    if (row === 0) {
      draft.instruction = words;
    } else if (row <= draft.steps.length) {
      draft.steps[row - 1].instruction = words;
    } else {
      draft.steps.push({ instruction: words, refs: [] });
    }
  }

  /** Once the focus leaves the rows, a row that says nothing and brings no picture is kept only at the end. */
  function onfocusout(event: FocusEvent) {
    const to = event.relatedTarget as Node | null;
    if (to && box?.contains(to)) {
      return;
    }
    const kept = tidied(draft.steps);
    if (kept.length !== draft.steps.length) {
      draft.steps = kept;
    }
  }

  const grip = (row: number) =>
    box?.querySelector<HTMLElement>(`[data-row-grip="${row}"]`) ?? null;

  /** Puts row `from` at `to`, with its pictures, and the focus on its grip there. */
  async function move(from: number, to: number) {
    const next = reordered(draft, from, to);
    draft.instruction = next.instruction;
    draft.refs = next.refs;
    draft.steps = next.steps;
    await tick();
    grip(to)?.focus();
  }

  function ongripkey(row: number, event: KeyboardEvent) {
    if (event.key !== "ArrowUp" && event.key !== "ArrowDown") {
      return;
    }
    event.preventDefault();
    const to = stepped(row, event.key === "ArrowUp" ? -1 : 1, held);
    if (to !== null) {
      void move(row, to);
    }
  }

  /** How far the pointer goes before a press on a grip is a drag. */
  const SLOP = 4;
  /** A grip that is pressed: where, and once it is a drag, the gap it points at. */
  let pressed = $state<{
    row: number;
    y: number;
    pointer: number;
    gap: number | null;
  } | null>(null);

  /** Where the rows the form holds lie. */
  function boxes() {
    const shown = box?.querySelectorAll<HTMLElement>("[data-row]") ?? [];
    return [...shown].slice(0, held).map((one) => one.getBoundingClientRect());
  }

  function onpointerdown(row: number, event: PointerEvent) {
    if (event.button !== 0) {
      return;
    }
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    pressed = { row, y: event.clientY, pointer: event.pointerId, gap: null };
  }

  function onpointermove(event: PointerEvent) {
    if (!pressed || event.pointerId !== pressed.pointer) {
      return;
    }
    if (pressed.gap === null && Math.abs(event.clientY - pressed.y) < SLOP) {
      return;
    }
    pressed.gap = gapAt(boxes(), event.clientY);
  }

  function onpointerup(event: PointerEvent) {
    if (!pressed || event.pointerId !== pressed.pointer) {
      return;
    }
    const { row, gap } = pressed;
    pressed = null;
    const to = gap === null ? null : landing(row, gap);
    if (to !== null) {
      void move(row, to);
    }
  }

  /** The line that shows where a dragged row goes: before row `gap`, or after the last. */
  const line = $derived(
    pressed?.gap != null && landing(pressed.row, pressed.gap) !== null
      ? pressed.gap
      : null,
  );

  function onkeyup(event: KeyboardEvent) {
    if (event.key === "Escape" && pressed) {
      pressed = null;
    }
  }

  /** The row that pictures are dragged over. */
  let over = $state<number | null>(null);

  function ondrop(row: number, event: DragEvent) {
    event.preventDefault();
    over = null;
    const files = images(event.dataTransfer, true);
    if (files.length > 0) {
      onfiles(row, files);
      return;
    }
    const urls = imageUrls(event.dataTransfer, true);
    if (urls.length > 0) {
      onurls?.(row, urls);
    }
  }

  function onpaste(row: number, event: ClipboardEvent) {
    const files = images(event.clipboardData, true);
    if (files.length > 0) {
      event.preventDefault();
      onfiles(row, files);
      return;
    }
    const urls = imageUrls(event.clipboardData, true);
    if (urls.length > 0) {
      event.preventDefault();
      onurls?.(row, urls);
    }
  }

  /** Takes picture `n` of row `row` off; the focus goes to the picture that took its place, or to the row's button. */
  async function clear(row: number, n: number) {
    onclear(row, n);
    await tick();
    const next =
      document.getElementById(`row-${row}-ref-${n}`) ??
      document.getElementById(`row-${row}-ref-${n - 1}`);
    (next ?? document.getElementById(`row-${row}-add`))?.focus();
  }
</script>

<svelte:window onkeydown={onkeyup} />

<ol class="rows" bind:this={box} {onfocusout} aria-label="指示の行">
  {#each rows as row, r (r)}
    {@const full = row.refs.length >= refsRoom(draft, info, r)}
    <li
      class="row"
      class:over={over === r}
      class:before={line === r}
      class:after={line === held && r === held - 1}
      class:dragged={pressed?.gap != null && pressed.row === r}
      data-row={r}
      ondragover={(event) => {
        event.preventDefault();
        over = r;
      }}
      ondragleave={() => (over = null)}
      ondrop={(event) => ondrop(r, event)}
    >
      <!-- a row moves among others: alone, or at the end where the next is written, it keeps
           the place of its grip -->
      {#if r < held && held > 1}
        <button
          class="icon-btn grip"
          type="button"
          data-row-grip={r}
          aria-label={`${named(r)}を動かす`}
          title="つかんで動かす（上下の矢印キーでも動かせます）"
          onkeydown={(event) => ongripkey(r, event)}
          onpointerdown={(event) => onpointerdown(r, event)}
          {onpointermove}
          {onpointerup}
          onpointercancel={() => (pressed = null)}
        >
          <Icon name="grip-vertical" />
        </button>
      {:else}
        <span class="grip" aria-hidden="true"></span>
      {/if}
      {#if r === 0}
        <textarea
          bind:this={first}
          rows="1"
          value={row.instruction}
          aria-label="どんな絵にするか"
          placeholder={placeholder(r)}
          oninput={(event) => write(r, event.currentTarget.value)}
          {onkeydown}></textarea>
      {:else}
        <textarea
          rows="1"
          value={row.instruction}
          aria-label={named(r)}
          placeholder={placeholder(r)}
          oninput={(event) => write(r, event.currentTarget.value)}
          {onkeydown}></textarea>
      {/if}
      <button
        class="icon-btn add"
        type="button"
        id={`row-${r}-add`}
        aria-label={`${named(r)}の設定画を足す`}
        title="設定画を足す（落とす・貼り付けでも入れられます）"
        disabled={full}
        onclick={() => onchoose(r)}
        onpaste={(event) => onpaste(r, event)}
      >
        <Icon name="image-plus" />
      </button>
      {#if row.refs.length > 0}
        <ul class="refs">
          {#each row.refs as pick, n (n)}
            {@const name = `${named(r)}の設定画 ${n + 1}`}
            <li>
              {#if pick.kind === "gone"}
                <span class="lost" title="無くなりました">
                  <Icon name="alert-triangle" />
                  <span class="hidden">{name}は無くなりました</span>
                </span>
              {:else}
                <img src={pickThumb(pick)} alt={name} />
              {/if}
              <button
                class="icon-btn remove"
                type="button"
                id={`row-${r}-ref-${n}`}
                aria-label={`${name}を外す`}
                title="外す"
                onclick={() => void clear(r, n)}
              >
                <Icon name="x" />
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </li>
  {/each}
</ol>

<style lang="sass">
  .rows
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    margin: 0
    padding: 0
    list-style: none

  // the grip, the words and the button that adds pictures; the pictures under the words
  .row
    position: relative
    display: grid
    grid-template-columns: 36px minmax(0, 1fr) 36px
    align-items: start
    gap: var(--sp-1) var(--sp-2)
    border-radius: var(--radius-md)

  .row.over
    outline: 1px solid var(--c-accent)
    background: var(--c-accent-subtle)

  .row.dragged
    outline: 1px solid var(--c-accent)
    background: var(--c-accent-subtle)

  // where a dragged row goes
  .row.before::before, .row.after::after
    content: ""
    position: absolute
    right: 0
    left: 0
    height: 2px
    background: var(--c-accent)

  .row.before::before
    top: calc(-1 * var(--sp-1) - 1px)

  .row.after::after
    bottom: calc(-1 * var(--sp-1) - 1px)

  .grip
    width: 36px
    height: 36px
    margin-top: 4px
    color: var(--c-muted)
    cursor: grab
    // a finger that takes the grip moves the row, not the page
    touch-action: none

  .add
    margin-top: 4px

  .add:disabled
    cursor: default
    opacity: .5

  textarea
    width: 100%
    min-height: 44px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font: inherit
    font-size: var(--fs-lg)
    line-height: 1.6
    resize: none
    // as tall as what is written
    field-sizing: content

    &::placeholder
      color: var(--c-muted)

  .refs
    grid-column: 2 / 4
    display: flex
    flex-wrap: wrap
    gap: var(--sp-1)
    margin: 0
    padding: 0
    list-style: none

    li
      position: relative
      display: flex
      align-items: center
      justify-content: center
      width: 64px
      height: 48px
      overflow: hidden
      border: 1px solid var(--c-border)
      border-radius: var(--radius-sm)
      background: var(--c-surface)

    img
      width: 100%
      height: 100%
      object-fit: contain

  .lost
    color: var(--c-danger)

  // drawn over the picture: white on the scrim, whatever the picture's colours
  .remove
    position: absolute
    top: 0
    right: 0
    width: 24px
    height: 24px
    border-radius: 0 0 0 var(--radius-sm)
    background: var(--c-scrim)
    color: #fff
    font-size: 12px

  .remove:hover
    background: var(--c-scrim)
</style>
