<script lang="ts">
  import { onDestroy, tick, untrack } from "svelte";

  import {
    choiceName,
    choose,
    present,
    rows,
    stepped,
    templatesOrder,
    unchoose,
    unregistrable,
  } from "./after";
  import { fetchFlow, postOrder, putFlow, type Job } from "./api";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";
  import {
    openTemplates,
    refreshTemplates,
    shelf,
    templatesHere,
  } from "./shelf.svelte";
  import { templateProblem } from "./templates";

  let {
    job,
    frame,
    onordered,
    onclose,
  }: {
    /** The video whose frame is post-processed: the still goes under its label. */
    job: Job;
    /** The frame on show, cut out as a PNG: which of how many. */
    frame: { file: File; n: number; of: number };
    /** The still was ordered: the desk answered with it. */
    onordered: (job: Job) => void;
    onclose: () => void;
  } = $props();

  const label = untrack(() => job.label);
  /** The most templates a still is made by: one for each of its steps. */
  const most = $derived(shelf.info?.max_steps ?? 1);
  const mostTakes = $derived(shelf.info?.max_takes ?? 1);
  const list = $derived(templatesHere());
  /** The flow of the label, once it was read: the templates chosen, in their order, and how many takes. */
  let chosen = $state<string[] | null>(null);
  let takes = $state(1);
  /** The templates chosen that are still kept: one removed meanwhile drops out. */
  const ids = $derived(present(chosen ?? [], list));
  const lines = $derived(rows(ids, most));
  let sending = $state(false);
  let problem = $state<string | null>(null);
  const unready = $derived(unregistrable(ids, sending));
  let box = $state<HTMLElement | undefined>();
  const picture = URL.createObjectURL(untrack(() => frame.file));
  onDestroy(() => URL.revokeObjectURL(picture));

  /** Where a change of the flow waits for the ones before it: each is kept after the one before. */
  let line: Promise<unknown> = Promise.resolve();

  /** Keeps the flow as it is now, after the changes before it. */
  function keep() {
    const flow = { templates: [...ids], takes };
    line = line.then(() =>
      putFlow(label, flow).catch((error: unknown) => {
        problem = templateProblem(error);
      }),
    );
  }

  /** The select of row `k`, or the button that registers the frame. */
  const field = (k: number) =>
    box?.querySelector<HTMLElement>(`#after-${k}`) ?? null;

  // the flow the label keeps, and its templates as they are now: the window begins with them,
  // the focus on the first row while none is chosen, else on what registers the frame
  void (async () => {
    const [flow] = await Promise.all([
      fetchFlow(label).catch(() => ({ templates: [], takes: 1 })),
      refreshTemplates().catch(() => undefined),
    ]);
    takes = Math.min(Math.max(flow.takes, 1), mostTakes);
    chosen = flow.templates;
    await tick();
    (ids.length === 0
      ? field(0)
      : box?.querySelector<HTMLElement>(".register")
    )?.focus();
  })();

  /** What the select of a row says in whole, a long name cut short in it: nothing for the empty row. */
  function nameOf(id: string | null): string | undefined {
    const one = list.find((template) => template.id === id);
    return one ? choiceName(one) : undefined;
  }

  /** Chooses template `id` in row `k`: in the empty row under the others, it is added after them. */
  function pick(k: number, id: string) {
    if (id === "") {
      return;
    }
    chosen = choose(ids, k, id, most);
    keep();
  }

  /** Takes row `k` out of the flow; the focus goes on to the row that took its place. */
  async function drop(k: number) {
    chosen = unchoose(ids, k);
    keep();
    await tick();
    field(k)?.focus();
  }

  function setTakes(to: number) {
    if (Number.isInteger(to) && to !== takes) {
      takes = Math.min(Math.max(to, 1), mostTakes);
      keep();
    }
  }

  /** Orders a still of the frame, made by the templates in their order: the window closes, and the focus goes back to what opened it. */
  async function register() {
    if (unready) {
      return;
    }
    sending = true;
    problem = null;
    try {
      await line;
      const made = await postOrder(
        templatesOrder(frame.file, ids, takes, label),
      );
      onordered(made);
      onclose();
    } catch (error) {
      problem = templateProblem(error);
    } finally {
      sending = false;
    }
  }
</script>

<Modal title="後処理" wide {onclose}>
  <div class="after" bind:this={box}>
    <section class="flow" aria-label="調整テンプレートの並び">
      <h3>調整テンプレートの並び</h3>
      {#if chosen === null}
        <p class="none">読み込んでいます</p>
      {:else if list.length === 0}
        <p class="none">
          調整テンプレートはまだありません。出来た静止画の札の「調整テンプレートとして保存」で足せます。
        </p>
      {:else}
        <ol class="rows">
          {#each lines as id, k (k)}
            <li>
              <span class="step" aria-hidden="true">{k + 1}</span>
              <select
                id={`after-${k}`}
                aria-label={`${k + 1} 段目`}
                title={nameOf(id)}
                value={id ?? ""}
                onchange={(event) => pick(k, event.currentTarget.value)}
              >
                {#if id === null}
                  <option value="">選んでください</option>
                {/if}
                {#each list as one (one.id)}
                  <option value={one.id} disabled={!one.offered}
                    >{choiceName(one)}</option
                  >
                {/each}
              </select>
              <button
                class="icon-btn"
                type="button"
                aria-label={`${k + 1} 段目を外す`}
                title="外す"
                disabled={id === null}
                onclick={() => void drop(k)}
              >
                <Icon name="x" />
              </button>
            </li>
          {/each}
        </ol>
      {/if}
      <button class="btn tidy" type="button" onclick={openTemplates}>
        調整テンプレートを整理
      </button>
    </section>

    <label class="takes">
      <span>提示数</span>
      <input
        type="number"
        min="1"
        max={mostTakes}
        inputmode="numeric"
        value={takes}
        onkeydown={(event) => {
          if (event.key === "ArrowUp" || event.key === "ArrowDown") {
            event.preventDefault();
            setTakes(
              stepped(takes, event.key === "ArrowUp" ? 1 : -1, mostTakes),
            );
          }
        }}
        onchange={(event) => {
          setTakes(Number(event.currentTarget.value));
          event.currentTarget.value = String(takes);
        }}
      />
    </label>

    <section class="frame" aria-label="見ているコマ">
      <img src={picture} alt={`見ているコマ（${frame.n} / ${frame.of}）`} />
      <span class="at">コマ {frame.n} / {frame.of}</span>
      <button
        class="btn register"
        type="button"
        disabled={unready !== null}
        title={unready ?? undefined}
        onclick={() => void register()}
      >
        見ているコマを登録
      </button>
    </section>

    {#if problem}
      <p class="problem" role="alert">
        <Icon name="alert-triangle" />
        <span>{problem}</span>
      </p>
    {/if}
  </div>
</Modal>

<style lang="sass">
  .after
    display: flex
    flex-direction: column
    gap: var(--sp-4)

  h3
    margin: 0 0 var(--sp-2)
    font-size: var(--fs-sm)
    font-weight: 400
    color: var(--c-muted)

  .flow
    display: flex
    flex-direction: column
    align-items: flex-start

  .rows
    align-self: stretch
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    margin: 0 0 var(--sp-2)
    padding: 0
    list-style: none

  // the number of the step, the template, and what takes it out, on one line
  .rows li
    display: grid
    grid-template-columns: 1.5em minmax(0, 1fr) auto
    align-items: center
    gap: var(--sp-2)

  .step
    color: var(--c-muted)
    font-size: var(--fs-sm)
    font-variant-numeric: tabular-nums
    text-align: right

  select, input
    width: 100%
    min-width: 0
    padding: var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font: inherit
    text-overflow: ellipsis

  .icon-btn:disabled
    cursor: default
    opacity: .5

  .tidy
    align-self: flex-start

  .takes
    display: flex
    align-items: center
    gap: var(--sp-2)
    font-size: var(--fs-sm)
    color: var(--c-muted)

    input
      width: 6em
      color: var(--c-on-surface)
      font-variant-numeric: tabular-nums

  // the frame, small, with which it is, and what registers it beside them
  .frame
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2) var(--sp-3)

    img
      display: block
      height: 72px
      max-width: 100%
      border: 1px solid var(--c-border)
      border-radius: var(--radius-sm)
      object-fit: contain

  .at
    color: var(--c-muted)
    font-size: var(--fs-sm)
    font-variant-numeric: tabular-nums

  .register
    margin-left: auto

  .none
    margin: 0 0 var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .problem
    display: flex
    align-items: flex-start
    gap: var(--sp-2)
    margin: 0
    padding: var(--sp-2)
    border-radius: var(--radius-sm)
    background: var(--c-danger-subtle)
    color: var(--c-danger)
    font-size: var(--fs-sm)
</style>
