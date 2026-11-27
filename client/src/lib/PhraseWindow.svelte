<script lang="ts" module>
  /** What a window of phrases is for: to register the words of a row, or to tidy the phrases. */
  export type PhraseAsk = { kind: "add"; text: string } | { kind: "tidy" };
</script>

<script lang="ts">
  import { tick } from "svelte";

  import {
    addPhrase,
    arrangePhrases,
    changePhrase,
    removePhrase,
    type Phrase,
  } from "./api";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";
  import { moved } from "./order";
  import { phraseProblem } from "./phrases";
  import { keepPhrases, phrasesHere, refreshPhrases } from "./shelf.svelte";

  let {
    label,
    asked,
    onclose,
  }: {
    /** The label the phrases are kept under: that of the tab the window was opened under. */
    label: string;
    asked: PhraseAsk;
    onclose: () => void;
  } = $props();

  let name = $state("");
  let busy = $state(false);
  /** Where a change waits for the ones before it: they are sent one after the other, so that each is made on what the one before made. */
  let line: Promise<unknown> = Promise.resolve();
  let problem = $state<string | null>(null);
  let box = $state<HTMLElement | undefined>();
  const list = $derived(phrasesHere());

  /** Makes a change, after those before it, and keeps the phrases it answers with. Answers whether it was made; if not, `problem` says why, and the phrases are read again. `change` answers `null` for a change there is nothing left to make. */
  function make(
    change: () => Promise<Phrase[] | null> | null,
  ): Promise<boolean> {
    const made = line.then(async () => {
      busy = true;
      problem = null;
      try {
        const answer = await change();
        if (answer) {
          keepPhrases(label, answer);
        }
        return answer !== null;
      } catch (error) {
        problem = phraseProblem(error);
        await refreshPhrases().catch(() => undefined);
        return false;
      } finally {
        busy = false;
      }
    });
    line = made;
    return made;
  }

  async function add(text: string) {
    if (await make(() => addPhrase(label, { name, text }))) {
      onclose();
    }
  }

  /** Gives a phrase another name or other words, once the field is left changed. */
  function save(phrase: Phrase, change: { name?: string; text?: string }) {
    void make(() => changePhrase(label, phrase.id, change));
  }

  /** The button `what` of the phrase at `n` (from 0), in this window. */
  const button = (n: number, what: "up" | "down" | "remove") =>
    box?.querySelector<HTMLButtonElement>(`#phrase-${n}-${what}`) ?? null;

  /** Puts a phrase one place up or down, from where it is once the changes before are made; the focus goes along with it. */
  async function move(phrase: Phrase, by: -1 | 1) {
    let to = -1;
    const done = await make(() => {
      const ids = list.map((one) => one.id);
      const from = ids.indexOf(phrase.id);
      to = from + by;
      return from === -1 || to < 0 || to >= ids.length
        ? null
        : arrangePhrases(label, moved(ids, from, to));
    });
    if (done) {
      await tick();
      const same = button(to, by < 0 ? "up" : "down");
      (same?.disabled ? button(to, by < 0 ? "down" : "up") : same)?.focus();
    }
  }

  /** Removes a phrase; the focus goes to the one that took its place, or to the one before it. */
  async function remove(phrase: Phrase) {
    const n = list.indexOf(phrase);
    if (await make(() => removePhrase(label, phrase.id))) {
      await tick();
      const next = button(n, "remove") ?? button(n - 1, "remove");
      (
        next ??
        box
          ?.closest('[role="dialog"]')
          ?.querySelector<HTMLElement>(".modal-head button")
      )?.focus();
    }
  }
</script>

{#if asked.kind === "add"}
  {@const text = asked.text}
  <Modal title="頻出命令に登録" {onclose}>
    <form
      class="phrase-form"
      onsubmit={(event) => {
        event.preventDefault();
        void add(text);
      }}
    >
      <p class="words">{text}</p>
      <input
        type="text"
        aria-label="呼び名"
        placeholder="呼び名（無くてもかまいません）"
        maxlength="24"
        data-autofocus
        bind:value={name}
      />
      {#if problem}
        <p class="problem" role="alert">{problem}</p>
      {/if}
      <div class="actions">
        <button class="btn" type="submit" disabled={busy}>登録</button>
      </div>
    </form>
  </Modal>
{:else}
  <Modal title="頻出命令を整理" wide {onclose}>
    <div class="tidy" bind:this={box}>
      {#if problem}
        <p class="problem" role="alert">{problem}</p>
      {/if}
      {#if list.length === 0}
        <p class="none">
          頻出命令はまだありません。静止画の行のメニューの「頻出命令に登録」で足せます。
        </p>
      {:else}
        <ol class="phrases">
          {#each list as phrase, n (phrase.id)}
            {@const at = `${n + 1} 番目`}
            <li>
              <!-- one line, which a long name wraps in on a narrow window -->
              <textarea
                class="name"
                rows="1"
                value={phrase.name}
                aria-label={`${at}の呼び名`}
                placeholder="呼び名"
                maxlength="24"
                onkeydown={(event) => {
                  if (event.key === "Enter") {
                    event.preventDefault();
                  }
                }}
                onchange={(event) =>
                  save(phrase, { name: event.currentTarget.value })}></textarea>
              <span class="ops">
                <button
                  class="icon-btn"
                  type="button"
                  id={`phrase-${n}-up`}
                  aria-label={`${at}を上へ`}
                  title="上へ"
                  disabled={n === 0}
                  onclick={() => void move(phrase, -1)}
                >
                  <Icon name="chevron-up" />
                </button>
                <button
                  class="icon-btn"
                  type="button"
                  id={`phrase-${n}-down`}
                  aria-label={`${at}を下へ`}
                  title="下へ"
                  disabled={n === list.length - 1}
                  onclick={() => void move(phrase, 1)}
                >
                  <Icon name="chevron-down" />
                </button>
                <button
                  class="icon-btn danger"
                  type="button"
                  id={`phrase-${n}-remove`}
                  aria-label={`${at}を消す`}
                  title="消す"
                  onclick={() => void remove(phrase)}
                >
                  <Icon name="trash" />
                </button>
              </span>
              <textarea
                rows="1"
                value={phrase.text}
                aria-label={`${at}の文`}
                onchange={(event) =>
                  save(phrase, { text: event.currentTarget.value })}></textarea>
            </li>
          {/each}
        </ol>
      {/if}
    </div>
  </Modal>
{/if}

<style lang="sass">
  .phrase-form
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  // the words that are registered, as the row says them
  .words
    margin: 0
    padding: var(--sp-2) var(--sp-3)
    border-left: 2px solid var(--c-border)
    color: var(--c-on-surface)
    font-size: var(--fs-sm)
    white-space: pre-wrap
    overflow-wrap: anywhere

  input, textarea
    width: 100%
    min-width: 0
    padding: var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font: inherit

    &::placeholder
      color: var(--c-muted)

  textarea
    resize: none
    line-height: 1.6
    // as tall as what is written
    field-sizing: content

  .phrases
    display: flex
    flex-direction: column
    gap: var(--sp-3)
    margin: 0
    padding: 0
    list-style: none

  // the name and what is done to the phrase on one line, its words under them
  .phrases li
    display: grid
    grid-template-columns: minmax(0, 1fr) auto
    gap: var(--sp-1) var(--sp-2)
    padding-bottom: var(--sp-3)
    border-bottom: 1px solid var(--c-border)

  .phrases li:last-child
    padding-bottom: 0
    border-bottom: none

  .ops
    display: flex
    gap: var(--sp-1)

  .icon-btn:disabled
    cursor: default
    opacity: .5

  textarea:not(.name)
    grid-column: 1 / 3

  .none
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .problem
    margin: 0 0 var(--sp-3)
    padding: var(--sp-2)
    border-radius: var(--radius-sm)
    background: var(--c-danger-subtle)
    color: var(--c-danger)
    font-size: var(--fs-sm)

  .phrase-form .problem
    margin: 0

  .actions
    display: flex
    justify-content: flex-end
    gap: var(--sp-2)
</style>
