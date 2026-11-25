<script lang="ts">
  import { tick, untrack } from "svelte";

  import { Refused, translate } from "./api";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  let {
    passage,
    context,
    onreplace,
    onclose,
  }: {
    /** The English passage of the prompt that is read, and replaced. */
    passage: string;
    /** The prompt it stands in. */
    context: string;
    /** Put these words in the place of the passage. */
    onreplace: (english: string) => void;
    onclose: () => void;
  } = $props();

  /** What the passage says in Japanese: the LLM's translation, then what the user makes of it. */
  let japanese = $state("");
  /** The English written from the Japanese: what would take the place of the passage. */
  let english = $state<string | null>(null);
  /** Which way the LLM is translating now. */
  let busy = $state<"ja" | "en" | null>(null);
  /** The way a translation failed. */
  let failed = $state<"ja" | "en" | null>(null);
  /** It failed because the passage is longer than the LLM is asked to translate. */
  let tooLong = $state(false);
  let box = $state<HTMLTextAreaElement | undefined>();
  /** What the last translation did not keep of the spoken words and the picture tags. */
  let lost = $state<string[]>([]);
  let replacing = $state<HTMLButtonElement | undefined>();
  /** Breaks off the request that is under way. */
  let asked: AbortController | null = null;

  async function ask(to: "ja" | "en", text: string): Promise<string | null> {
    asked?.abort();
    const mine = new AbortController();
    asked = mine;
    // what was pressed cannot be pressed meanwhile: the focus stays in the window
    box?.focus();
    busy = to;
    failed = null;
    lost = [];
    try {
      const answer = await translate(
        { text, to, context, replaces: to === "en" ? passage : undefined },
        mine.signal,
      );
      lost = answer.lost;
      return answer.text;
    } catch (error) {
      if (!mine.signal.aborted) {
        failed = to;
        tooLong = error instanceof Refused && error.error === "text_too_long";
      }
      return null;
    } finally {
      if (asked === mine) {
        asked = null;
        busy = null;
      }
    }
  }

  /** Reads the passage: the LLM says in Japanese what it says. */
  async function read() {
    const said = await ask("ja", passage);
    if (said !== null) {
      japanese = said;
    }
  }

  /** Writes English from the Japanese as it stands. The focus goes to what puts it into the prompt. */
  async function write() {
    if (busy !== null || japanese.trim() === "") {
      return;
    }
    english = null;
    const written = await ask("en", japanese);
    if (written !== null) {
      english = written;
      await tick();
      replacing?.focus();
    }
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      void write();
    }
  }

  // read once, when the window opens: what it was opened with does not change under it
  $effect(() => {
    untrack(() => void read());
    return () => asked?.abort();
  });
</script>

<Modal title="訳し直す" wide {onclose}>
  <p class="text" lang="en" role="note" aria-label="今の英文">{passage}</p>

  <textarea
    bind:this={box}
    bind:value={japanese}
    rows="4"
    lang="ja"
    aria-label="日本語の訳"
    readonly={busy !== null}
    data-autofocus
    oninput={() => (english = null)}
    {onkeydown}></textarea>

  {#if busy}
    <p class="line" role="status">
      <span class="spinner" aria-hidden="true"></span>
      {busy === "ja" ? "訳しています" : "英語にしています"}
    </p>
  {:else if failed}
    <p class="line danger" role="alert">
      <Icon name="alert-triangle" />
      <span>
        {#if tooLong}
          長すぎて訳せません。短い範囲を選んでください
        {:else}
          {failed === "ja" ? "訳せませんでした" : "英語にできませんでした"}
        {/if}
      </span>
      {#if failed === "ja" && !tooLong}
        <button
          class="icon-btn"
          type="button"
          aria-label="もう一度訳す"
          title="もう一度訳す"
          onclick={() => void read()}
        >
          <Icon name="refresh-cw" />
        </button>
      {/if}
    </p>
  {/if}

  {#if english !== null}
    <p class="text new" lang="en" role="status" aria-label="新しい英文">
      {english}
    </p>
  {/if}

  {#if lost.length > 0}
    <p class="line danger" role="status">
      <Icon name="alert-triangle" />
      <span>訳に残らなかった部分: {lost.join("・")}</span>
    </p>
  {/if}

  <div class="actions">
    <button
      class="btn"
      type="button"
      disabled={busy !== null || japanese.trim() === ""}
      onclick={() => void write()}
    >
      英語にする
    </button>
    <button
      class="btn"
      type="button"
      bind:this={replacing}
      disabled={english === null || busy !== null}
      onclick={() => english !== null && onreplace(english)}
    >
      置き換える
    </button>
  </div>
</Modal>

<style lang="sass">
  // The passage as it is, and as it would be: read, not written in.
  .text
    margin: 0 0 var(--sp-3)
    padding: var(--sp-2) var(--sp-3)
    border-left: 2px solid var(--c-border)
    color: var(--c-muted)
    font-size: var(--fs-sm)
    line-height: 1.6
    white-space: pre-wrap
    overflow-wrap: anywhere

    // what would take its place stands out from what is there
    &.new
      color: var(--c-on-surface)

  textarea
    display: block
    width: 100%
    margin-bottom: var(--sp-3)
    padding: var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface)
    color: var(--c-on-surface)
    font: inherit
    line-height: 1.6
    resize: vertical

  .line
    display: flex
    align-items: center
    gap: var(--sp-2)
    min-height: 36px
    margin: 0 0 var(--sp-3)
    font-size: var(--fs-sm)
    overflow-wrap: anywhere

    .spinner
      flex-shrink: 0
      margin-right: 0

    span
      min-width: 0

    &.danger
      color: var(--c-danger)

  .actions
    display: flex
    flex-wrap: wrap
    justify-content: flex-end
    gap: var(--sp-2)
</style>
