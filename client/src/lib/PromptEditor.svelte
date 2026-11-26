<script lang="ts">
  import { tick } from "svelte";

  import { passageAt, replaceSpan, type Span } from "./passage";
  import Retranslate from "./Retranslate.svelte";
  import { quoted, type Wrote } from "./view";

  let {
    value = $bindable(),
    wrote,
    still = false,
    writing,
    problem,
    outdated,
    onwrite,
    onstop,
    onkeydown,
  }: {
    /** The prompt for the video model, as it is written and changed here. */
    value: string;
    /** What the LLM last wrote for the form. */
    wrote: Wrote | null;
    /** The prompt is that of a still. */
    still?: boolean;
    /** The LLM is writing the prompt. */
    writing: boolean;
    /** Why no prompt was written, and the reason behind it. */
    problem: { text: string; reason: string | null } | null;
    /** The order was changed since the LLM wrote its prompt. */
    outdated: boolean;
    /** Have the LLM write the prompt. */
    onwrite: () => void;
    /** Break the writing off. */
    onstop: () => void;
    onkeydown: (event: KeyboardEvent) => void;
  } = $props();

  let box = $state<HTMLTextAreaElement | undefined>();
  let writer = $state<HTMLButtonElement | undefined>();
  let again = $state<HTMLButtonElement | undefined>();
  /** Where the caret or the selection of the prompt is, for as long as the focus is in it or went from it straight to the button. */
  let caret = $state<Span | null>(null);
  /** The passage a translation would be asked for. */
  const passage = $derived(
    caret && !writing ? passageAt(value, caret.start, caret.end) : null,
  );
  /** The passage that is being translated anew, as it was when the window was opened. */
  let translating = $state<{ span: Span; text: string } | null>(null);

  /** Puts the focus into the prompt. */
  export function focus() {
    box?.focus({ preventScroll: true });
  }

  /** Whether the focus is still where the prompt was asked for, or nowhere: it may go on into the prompt then. Elsewhere, the user has gone on with something else. */
  export function awaited(): boolean {
    const active = document.activeElement;
    return active === writer || active === document.body || active === null;
  }

  function mark() {
    if (box) {
      caret = { start: box.selectionStart, end: box.selectionEnd };
    }
  }

  /** The focus leaves the prompt, or the button: the caret is forgotten unless it went from the one to the other. */
  function onblur(event: FocusEvent) {
    if (event.relatedTarget !== again && event.relatedTarget !== box) {
      caret = null;
    }
  }

  function open() {
    if (passage) {
      translating = {
        span: passage,
        text: value.slice(passage.start, passage.end),
      };
    }
  }

  /** Closes the window. The focus goes back into the prompt, with `span` selected. */
  async function back(span: Span) {
    translating = null;
    await tick();
    box?.focus({ preventScroll: true });
    box?.setSelectionRange(span.start, span.end);
    mark();
  }

  /** Puts `english` in the place of the passage. Done as typing is, where the browser can, so that it can be undone as typing is. */
  async function replace(english: string) {
    if (!translating || !box) {
      return;
    }
    const { span } = translating;
    const replaced = replaceSpan(value, span, english);
    translating = null;
    await tick();
    box.focus({ preventScroll: true });
    box.setSelectionRange(span.start, span.end);
    if (!document.execCommand("insertText", false, english)) {
      value = replaced.text;
      await tick();
    }
    box.setSelectionRange(replaced.span.start, replaced.span.end);
    mark();
  }
</script>

<div class="prompt">
  <div class="write">
    <!-- one button for both: the focus stays on it when the writing begins and ends -->
    <button
      class="btn"
      type="button"
      bind:this={writer}
      onclick={writing ? onstop : onwrite}
    >
      {writing ? "やめる" : "prompt を書かせる"}
    </button>
    {#if writing}
      <p class="writing" role="status">
        <span class="spinner" aria-hidden="true"></span>prompt を書いています
      </p>
    {/if}
  </div>

  {#if problem}
    <div class="problem" role="alert">
      <p>{problem.text}</p>
      {#if problem.reason}
        <details>
          <summary>詳しく</summary>
          <p>{problem.reason}</p>
        </details>
      {/if}
    </div>
  {/if}

  <textarea
    bind:this={box}
    bind:value
    rows="8"
    lang="en"
    aria-label={still ? "静止画の prompt" : "動画の prompt"}
    placeholder={`${still ? "静止画" : "動画"}の prompt（このまま使われます）`}
    readonly={writing}
    onfocus={mark}
    onselect={mark}
    onkeyup={mark}
    onpointerup={mark}
    oninput={mark}
    {onblur}
    {onkeydown}></textarea>

  <!-- after the prompt in the order of the keyboard, beside it on the page; a press of
       the mouse leaves the focus, and with it the selection, in the prompt -->
  <button
    class="btn again"
    type="button"
    bind:this={again}
    disabled={!passage}
    title="prompt の中で選んだ所、またはカーソルの在る文を訳し直します"
    onmousedown={(event) => event.preventDefault()}
    onclick={open}
    {onblur}
  >
    訳し直す
  </button>

  {#if outdated}
    <p class="note" role="status">
      指示や絵を変えた分は、書かせ直すと prompt に入ります
    </p>
  {/if}
  {#if wrote && wrote.leftOut.length > 0}
    <p class="note danger" role="status">
      prompt に入らなかった部分: {quoted(wrote.leftOut)}
    </p>
  {/if}
  {#if wrote && wrote.differs.length > 0}
    <p class="note danger" role="status">
      prompt が指示と食い違う所: {quoted(wrote.differs)}
    </p>
  {/if}
  {#if wrote && wrote.gist}
    <details class="said">
      <summary>書かれた手順を日本語で読む</summary>
      <p>{wrote.gist}</p>
    </details>
  {/if}
</div>

{#if translating}
  {@const { span, text } = translating}
  <Retranslate
    passage={text}
    context={value}
    onreplace={(english) => void replace(english)}
    onclose={() => void back(span)}
  />
{/if}

<style lang="sass">
  // Two buttons above the prompt: at the left what writes it, at the right what is done to
  // a passage of it. Everything else takes the whole width, one below the other.
  .prompt
    display: grid
    grid-template-columns: minmax(0, 1fr) auto
    align-items: center
    gap: var(--sp-2)
    min-width: 0

    > *
      grid-column: 1 / -1

  .write
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)
    grid-column: 1
    grid-row: 1
    min-width: 0

  .prompt > .again
    grid-column: 2
    grid-row: 1

  .writing
    display: flex
    align-items: center
    min-height: 36px
    margin: 0
    font-size: var(--fs-sm)

  textarea
    width: 100%
    padding: var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font: inherit
    font-size: var(--fs-sm)
    line-height: 1.6
    resize: vertical

    &::placeholder
      color: var(--c-muted)

  .note
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-xs)
    overflow-wrap: anywhere

    &.danger
      color: var(--c-danger)

  .problem
    padding: var(--sp-2)
    border-radius: var(--radius-sm)
    background: var(--c-danger-subtle)
    color: var(--c-danger)
    font-size: var(--fs-sm)

    p
      margin: 0
      overflow-wrap: anywhere

    summary
      width: fit-content
      cursor: pointer

  .said
    color: var(--c-muted)
    font-size: var(--fs-sm)

    summary
      width: fit-content
      cursor: pointer

    p
      margin: var(--sp-1) 0 0
      color: var(--c-on-surface)
      overflow-wrap: anywhere
</style>
