<script lang="ts">
  import { untrack } from "svelte";

  import {
    Refused,
    cancelJob,
    deleteJob,
    fetchExport,
    fetchInfo,
    fetchJobs,
    forgetExport,
    moveJob,
    postOrder,
    startExport,
    type Export,
    type Job,
    type Shape,
  } from "../lib/api";
  import {
    exportLine,
    exportRefusal,
    exportRunning,
    type ExportLine,
  } from "../lib/export";
  import Icon from "../lib/Icon.svelte";
  import JobCard from "../lib/JobCard.svelte";
  import { labelProblem } from "../lib/labels";
  import Modal from "../lib/Modal.svelte";
  import Picker from "../lib/Picker.svelte";
  import { refreshLabels, shelf } from "../lib/shelf.svelte";
  import Slot from "../lib/Slot.svelte";
  import {
    addRefs,
    draftFrom,
    emptyDraft,
    leftText,
    orderForm,
    refusalText,
    unfinished,
    usual,
    type Draft,
    type Pick,
  } from "../lib/view";

  /** How often the list is read while a video is in the making. */
  const POLL_MS = 1500;
  /** Every how many polls it is read while nothing is under way. */
  const IDLE_EVERY = 4;

  const SHAPES: { value: Shape; label: string }[] = [
    { value: "wide", label: "横" },
    { value: "tall", label: "縦" },
    { value: "square", label: "正方形" },
  ];

  /** A place a picture can go: one of the two ends, or reference picture `ref` (from 0). */
  type Target = "first" | "last" | { ref: number };

  const info = $derived(shelf.info);
  /** The jobs under the open tab. `null` until they are read: another tab's are never shown in their place. */
  let jobs = $state<Job[] | null>(null);
  let failed = $state(false);
  /** The last export of the open tab's label: its videos, joined and written to the depot. */
  let exported = $state<Export | null>(null);
  /** Why an export did not begin. */
  let exportProblem = $state<string | null>(null);
  let draft = $state<Draft | null>(null);
  /** What the form held on the other side: the R18 tabs and the others each keep their own, so that words and pictures written for an R18 label never show under another tab. */
  let shelved: Draft | null = null;
  /** The tab the form was last shown under, and whether its label was R18. */
  let formOf: { id: string; r18: boolean } | null = null;
  /** Counts the readings of the list, and names the newest one whose answer was shown. */
  let reading = 0;
  let shown = 0;
  let sending = $state(false);
  let problem = $state<string | null>(null);
  let now = $state(Date.now() / 1000);
  /** The slot a picture is being chosen for. */
  let choosing = $state<Target | null>(null);
  let pickerOpen = $state(false);
  let deleting = $state<Job | null>(null);
  /** The job that is being put under another label. */
  let moving = $state<Job | null>(null);
  let moveProblem = $state<string | null>(null);
  /** Where the focus goes back to when the question about a label is closed. */
  let moveBack: HTMLElement | null = null;
  const others = $derived(
    (shelf.labels ?? []).filter((label) => label.id !== shelf.current),
  );
  let fileInput = $state<HTMLInputElement | undefined>();
  let words = $state<HTMLTextAreaElement | undefined>();

  async function load() {
    const mine = ++reading;
    try {
      shelf.info ??= await fetchInfo();
      draft ??= emptyDraft(shelf.info);
      await refreshLabels();
      const label = shelf.current;
      const [list, last] = await Promise.all([
        fetchJobs(label),
        fetchExport(label),
      ]);
      // not shown: the answer for a tab that was left in the meantime, and one that is
      // older than what is on screen
      if (label === shelf.current && mine > shown) {
        shown = mine;
        jobs = list;
        exported = last;
        failed = false;
      }
    } catch {
      if (mine > shown) {
        failed = true;
      }
    }
  }

  /** The list was changed here: answers that are still on their way show it as it was. */
  function outdate() {
    shown = reading;
  }

  // The form follows the tab between labels of one kind. Between an R18 label and another
  // one it is put aside, and what was put aside on that side comes back.
  $effect(() => {
    const id = shelf.current;
    const label = shelf.labels?.find((label) => label.id === id);
    if (!label) {
      return;
    }
    untrack(() => {
      if (info && formOf && formOf.id !== id && formOf.r18 !== label.r18) {
        [draft, shelved] = [shelved ?? emptyDraft(info), draft];
        problem = null;
      }
      formOf = { id, r18: label.r18 };
    });
  });

  // Another tab: its jobs are read, and the ones on screen go at once.
  $effect(() => {
    void shelf.current;
    untrack(() => {
      outdate();
      jobs = null;
      exported = null;
      exportProblem = null;
      failed = false;
      void load();
    });
  });

  // An export asked for from a tab's menu is begun here, where its progress shows.
  $effect(() => {
    const label = shelf.asked;
    if (label !== null) {
      untrack(() => {
        shelf.asked = null;
        void begin(label);
      });
    }
  });

  $effect(() => {
    let polls = 0;
    const timer = window.setInterval(() => {
      now = Date.now() / 1000;
      polls += 1;
      if (document.hidden) {
        return;
      }
      if (
        !jobs ||
        unfinished(jobs) ||
        exportRunning(exported) ||
        polls % IDLE_EVERY === 0
      ) {
        void load();
      }
    }, POLL_MS);
    return () => window.clearInterval(timer);
  });

  function release(pick: Pick | null | undefined) {
    if (pick?.kind === "file") {
      URL.revokeObjectURL(pick.url);
    }
  }

  function put(target: Target, pick: Pick | null) {
    if (!draft) {
      return;
    }
    if (target === "first" || target === "last") {
      release(draft[target]);
      draft[target] = pick;
    } else if (pick === null) {
      release(draft.refs[target.ref]);
      draft.refs.splice(target.ref, 1);
    } else if (target.ref < draft.refs.length) {
      release(draft.refs[target.ref]);
      draft.refs[target.ref] = pick;
    } else {
      draft.refs.push(pick);
    }
  }

  function fromFile(file: File): Pick {
    return { kind: "file", file, url: URL.createObjectURL(file) };
  }

  /** Puts reference pictures after the ones already there, as many as one video takes. */
  function addMany(picks: Pick[]) {
    if (!draft || !info || picks.length === 0) {
      return;
    }
    const { refs, left } = addRefs(draft.refs, picks, info.max_refs);
    draft.refs = refs;
    left.forEach(release);
    problem = left.length > 0 ? leftText(left.length, info.max_refs) : null;
  }

  /** How many pictures the slot takes at once: every free place for a new reference picture, else one. */
  function room(target: Target | null): number {
    if (!draft || !info || target === null || typeof target === "string") {
      return 1;
    }
    return target.ref < draft.refs.length
      ? 1
      : info.max_refs - draft.refs.length;
  }

  /** Opens the file dialog for the slot being chosen for. */
  function openFiles() {
    if (fileInput) {
      // set here and not in the markup: the dialog opens before the markup would follow
      fileInput.multiple = room(choosing) > 1;
      fileInput.click();
    }
  }

  function choose(target: Target) {
    choosing = target;
    if (info?.depot) {
      pickerOpen = true;
    } else {
      openFiles();
    }
  }

  /** The user turns from the depot to files: the pictures marked so far go in first. */
  function filesInstead(marked: Pick[]) {
    pickerOpen = false;
    if (draft && info && room(choosing) > 1) {
      addMany(marked);
      if (draft.refs.length >= info.max_refs) {
        choosing = null;
        return;
      }
      choosing = { ref: draft.refs.length };
    }
    openFiles();
  }

  function chosen(picks: Pick[]) {
    if (choosing !== null && room(choosing) > 1) {
      addMany(picks);
    } else if (choosing !== null && picks.length > 0) {
      put(choosing, picks[0]);
    }
    pickerOpen = false;
    choosing = null;
  }

  function onfilechange() {
    chosen(Array.from(fileInput?.files ?? []).map(fromFile));
    if (fileInput) {
      fileInput.value = "";
    }
  }

  /** A frame cut out of a job's video becomes one end of the next video, in the same shape. */
  function useFrame(job: Job, end: "first" | "last", file: File) {
    if (!draft) {
      return;
    }
    put(end, fromFile(file));
    draft.shape = job.shape;
    problem = null;
    window.scrollTo({ top: 0, behavior: "smooth" });
  }

  async function order(ordered: Draft) {
    sending = true;
    problem = null;
    try {
      const job = await postOrder(orderForm(ordered, shelf.current));
      if (job.label === shelf.current) {
        outdate();
        jobs = [job, ...(jobs ?? [])];
      }
    } catch (error) {
      problem =
        error instanceof Refused
          ? refusalText(error.error, error.slot, error.message)
          : "送れませんでした。もう一度試してください";
    } finally {
      sending = false;
    }
  }

  function onsubmit(event: SubmitEvent) {
    event.preventDefault();
    if (draft && !sending) {
      void order(draft);
    }
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      if (draft && !sending) {
        void order(draft);
      }
    }
  }

  function edit(job: Job, from: "instruction" | "prompt") {
    if (draft) {
      [draft.first, draft.last, ...draft.refs].forEach(release);
    }
    draft = draftFrom(job, from);
    problem = null;
    window.scrollTo({ top: 0 });
    words?.focus();
  }

  async function cancel(job: Job) {
    await cancelJob(job.id).catch(() => undefined);
    outdate();
    await load();
  }

  async function remove(job: Job) {
    deleting = null;
    await deleteJob(job.id).catch(() => undefined);
    outdate();
    await load();
  }

  function askWhere(job: Job) {
    moveBack = document.activeElement as HTMLElement | null;
    moveProblem = null;
    moving = job;
  }

  function closeMove() {
    moving = null;
    moveBack?.focus();
    moveBack = null;
  }

  async function move(job: Job, label: string) {
    try {
      await moveJob(job.id, label);
    } catch (error) {
      moveProblem =
        error instanceof Refused
          ? labelProblem(error.error, error.message)
          : "移せませんでした。もう一度試してください";
      await load();
      return;
    }
    moving = null;
    outdate();
    jobs = (jobs ?? []).filter((other) => other.id !== job.id);
    await load();
  }

  /** Begins to write a label's videos to the depot. One that is under way already is shown as it stands. */
  async function begin(label: string) {
    exportProblem = null;
    try {
      const started = await startExport(label);
      if (label === shelf.current) {
        outdate();
        exported = started;
        // the tab may have been opened for this: its list is read now, not at the next poll
        void load();
      }
    } catch (error) {
      if (error instanceof Refused && error.error === "export_running") {
        await load();
      } else if (label === shelf.current) {
        exportProblem =
          error instanceof Refused
            ? `書き出しを始められませんでした（${exportRefusal(error.error, error.message)}）`
            : "書き出しを始められませんでした。もう一度試してください";
      }
    }
  }

  /** Puts away what the page says about an export that has ended. */
  async function putAway() {
    if (exportProblem !== null) {
      exportProblem = null;
      return;
    }
    await forgetExport(shelf.current).catch(() => undefined);
    outdate();
    exported = null;
    await load();
  }

  /** The line about the export, and the reason behind a failure. */
  const exportShown = $derived.by(
    (): { line: ExportLine; reason: string | null } | null => {
      if (exportProblem !== null) {
        return { line: { text: exportProblem, tone: "danger" }, reason: null };
      }
      return exported
        ? {
            line: exportLine(exported),
            reason: exported.failure?.message ?? null,
          }
        : null;
    },
  );

  function pickerTitle(target: Target | null): string {
    if (target === "first") {
      return "最初の絵を選ぶ";
    }
    if (target === "last") {
      return "最後の絵を選ぶ";
    }
    return "設定画を選ぶ";
  }
</script>

{#snippet unread()}
  {#if failed}
    <div class="state-wrap">
      <p class="state error">読み込みに失敗しました</p>
      <button class="btn" type="button" onclick={() => void load()}>
        再試行
      </button>
    </div>
  {:else}
    <p class="state">
      <span class="spinner" aria-hidden="true"></span>読み込み中…
    </p>
  {/if}
{/snippet}

<div
  class="content"
  id="panel"
  role="tabpanel"
  aria-labelledby={`tab-${shelf.current}`}
  data-state={jobs && draft ? "success" : failed ? "error" : "loading"}
>
  {#if !draft || !info}
    {@render unread()}
  {:else}
    <form class="order" {onsubmit}>
      <textarea
        bind:this={words}
        bind:value={draft.instruction}
        rows="4"
        aria-label="どんな動画にするか"
        placeholder={draft.raw
          ? "動画の prompt（このまま使われます）"
          : "どんな動画にしますか（日本語で書けます）"}
        {onkeydown}></textarea>

      <div class="slots">
        <Slot
          label="最初の絵"
          hint="動画の最初のコマになります"
          pick={draft.first}
          onchoose={() => choose("first")}
          onfiles={(files) => put("first", fromFile(files[0]))}
          onclear={() => put("first", null)}
        />
        <Slot
          label="最後の絵"
          hint="動画の最後のコマになります"
          pick={draft.last}
          onchoose={() => choose("last")}
          onfiles={(files) => put("last", fromFile(files[0]))}
          onclear={() => put("last", null)}
        />
        {#each draft.refs as pick, n (n)}
          <Slot
            label={draft.refs.length > 1 ? `設定画 ${n + 1}` : "設定画"}
            hint="人物や場所の見た目を伝えます。動画のコマにはなりません"
            {pick}
            onchoose={() => choose({ ref: n })}
            onfiles={(files) => put({ ref: n }, fromFile(files[0]))}
            onclear={() => put({ ref: n }, null)}
          />
        {/each}
        {#if draft.refs.length < info.max_refs}
          <Slot
            label="設定画"
            hint="人物や場所の見た目を伝えます。動画のコマにはなりません"
            pick={null}
            onchoose={() => choose({ ref: draft?.refs.length ?? 0 })}
            onfiles={(files) => addMany(files.map(fromFile))}
            onclear={() => undefined}
            many
          />
        {/if}
      </div>

      <div class="options">
        <fieldset>
          <legend>長さ</legend>
          {#each info.seconds as seconds (seconds)}
            <label>
              <input
                type="radio"
                name="seconds"
                value={seconds}
                bind:group={draft.seconds}
              />
              <span>{seconds} 秒</span>
            </label>
          {/each}
        </fieldset>
        <fieldset>
          <legend>向き</legend>
          {#each SHAPES as shape (shape.value)}
            <label>
              <input
                type="radio"
                name="shape"
                value={shape.value}
                bind:group={draft.shape}
              />
              <span>{shape.label}</span>
            </label>
          {/each}
        </fieldset>
        <button class="btn primary" type="submit" disabled={sending}>
          作る
        </button>
      </div>

      <details class="more">
        <summary>詳しい設定</summary>
        <label class="check">
          <input type="checkbox" bind:checked={draft.raw} />
          書いた文をそのまま prompt にする（Gemma に書き直させない）
        </label>
        <label class="seed">
          seed
          <input
            type="text"
            inputmode="numeric"
            pattern="[0-9]*"
            placeholder="毎回変える"
            bind:value={draft.seed}
          />
        </label>
      </details>

      {#if problem}
        <p class="problem" role="alert">{problem}</p>
      {/if}
    </form>

    <input
      class="file"
      type="file"
      accept="image/png,image/jpeg,image/webp"
      aria-label="絵のファイル"
      tabindex="-1"
      bind:this={fileInput}
      onchange={onfilechange}
    />

    {#if !jobs}
      {@render unread()}
    {:else}
      {#if failed}
        <p class="stale" role="status">最新の状態を読み込めていません</p>
      {/if}

      {#if exportShown}
        {@const { line, reason } = exportShown}
        <div class="export" role="group" aria-label="depot への書き出し">
          <p class="export-line" class:danger={line.tone === "danger"}>
            {#if line.tone === "busy"}
              <span class="spinner" aria-hidden="true"></span>
            {:else if line.tone === "danger"}
              <Icon name="alert-triangle" />
            {/if}
            <span role="status">{line.text}</span>
            {#if line.tone === "done" && exported?.page}
              <a href={exported.page} target="_blank" rel="noreferrer">
                depot で見る
              </a>
            {/if}
          </p>
          {#if line.tone !== "busy"}
            <span class="export-actions">
              {#if line.tone === "danger"}
                <button
                  class="icon-btn"
                  type="button"
                  aria-label="もう一度書き出す"
                  title="もう一度書き出す"
                  onclick={() => void begin(shelf.current)}
                >
                  <Icon name="refresh-cw" />
                </button>
              {/if}
              <button
                class="icon-btn"
                type="button"
                aria-label="閉じる"
                title="閉じる"
                onclick={() => void putAway()}
              >
                <Icon name="x" />
              </button>
            </span>
          {/if}
          {#if reason}
            <details>
              <summary>詳しく</summary>
              <p class="reason">{reason}</p>
            </details>
          {/if}
        </div>
      {/if}

      {#if jobs.length > 0}
        {@const list = jobs}
        <ul class="jobs" aria-label="作った動画">
          {#each list as job (job.id)}
            <JobCard
              {job}
              {now}
              usual={usual(list, job.seconds)}
              fps={info.fps}
              onframe={(end, file) => useFrame(job, end, file)}
              onagain={() => void order(draftFrom(job, "instruction"))}
              onedit={(from) => edit(job, from)}
              oncancel={() => void cancel(job)}
              ondelete={() => (deleting = job)}
              onmove={() => askWhere(job)}
            />
          {/each}
        </ul>
      {/if}
    {/if}
  {/if}
</div>

{#if pickerOpen}
  <Picker
    title={pickerTitle(choosing)}
    room={room(choosing)}
    onfiles={filesInstead}
    onpick={chosen}
    onclose={() => {
      pickerOpen = false;
      choosing = null;
    }}
  />
{/if}

{#if deleting}
  {@const job = deleting}
  <Modal title="動画を消す" onclose={() => (deleting = null)}>
    <p class="confirm">
      {job.video ? "この動画と、渡した絵を消します。" : "この記録を消します。"}
    </p>
    <div class="actions">
      <button
        class="btn"
        type="button"
        data-autofocus
        onclick={() => (deleting = null)}
      >
        やめる
      </button>
      <button class="btn danger" type="button" onclick={() => void remove(job)}>
        消す
      </button>
    </div>
  </Modal>
{/if}

{#if moving}
  {@const job = moving}
  <Modal title="ラベルを移す" onclose={closeMove}>
    {#if others.length === 0}
      <p class="nowhere">
        移す先のラベルがまだありません。題の行の「+」でラベルを足せます。
      </p>
    {/if}
    <div class="choices">
      {#each others as label, n (label.id)}
        <button
          class="choice"
          type="button"
          data-autofocus={n === 0 ? "" : undefined}
          onclick={() => void move(job, label.id)}
        >
          <span class="place">{label.name}</span>
          {#if label.r18}
            <span class="r18-mark">R18</span>
          {/if}
        </button>
      {/each}
    </div>
    {#if moveProblem}
      <p class="problem move-problem" role="alert">{moveProblem}</p>
    {/if}
  </Modal>
{/if}

<style lang="sass">
  .place
    min-width: 0
    overflow-wrap: anywhere

  .nowhere
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .move-problem
    margin-top: var(--sp-3)

  .order
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  textarea
    width: 100%
    padding: var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font: inherit
    font-size: var(--fs-lg)
    line-height: 1.6
    resize: vertical

    &::placeholder
      color: var(--c-muted)

  .slots
    display: grid
    grid-template-columns: repeat(auto-fill, minmax(132px, 1fr))
    gap: var(--sp-2)

  .options
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2) var(--sp-4)

  fieldset
    display: flex
    align-items: center
    gap: var(--sp-1)
    min-width: 0
    margin: 0
    padding: 0
    border: none

  legend
    float: left
    margin-right: var(--sp-2)
    padding: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

  fieldset label
    cursor: pointer

    input
      position: absolute
      opacity: 0
      pointer-events: none

    span
      display: block
      padding: var(--sp-1) var(--sp-3)
      border: 1px solid var(--c-border)
      border-radius: var(--radius-full)
      font-size: var(--fs-sm)
      line-height: 1.6
      white-space: nowrap

    &:hover span
      background: var(--c-hover-1)

    input:checked + span
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)

    input:focus-visible + span
      outline: 2px solid var(--c-accent)
      outline-offset: 2px

  .primary
    margin-left: auto
    padding: 10px var(--sp-5)
    border-color: var(--c-accent)
    background: var(--c-accent)
    color: var(--c-surface)
    font-size: var(--fs-lg)
    font-weight: 600

    &:hover:not(:disabled)
      background: var(--c-accent)
      filter: brightness(1.1)

  .more
    color: var(--c-muted)
    font-size: var(--fs-sm)

    summary
      width: fit-content
      cursor: pointer

    label
      display: flex
      align-items: center
      gap: var(--sp-2)
      margin-top: var(--sp-2)
      color: var(--c-on-surface)

    .seed input
      width: 12em
      padding: var(--sp-1) var(--sp-2)
      border: 1px solid var(--c-border)
      border-radius: var(--radius-sm)
      background: var(--c-surface-raised)
      color: var(--c-on-surface)
      font-size: var(--fs-sm)

  .problem
    margin: 0
    padding: var(--sp-2)
    border-radius: var(--radius-sm)
    background: var(--c-danger-subtle)
    color: var(--c-danger)
    font-size: var(--fs-sm)

  .file
    position: absolute
    width: 1px
    height: 1px
    opacity: 0
    pointer-events: none

  .stale
    margin: var(--sp-3) 0 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

  // What became of writing the label's videos to the depot: there only while there is something to tell.
  .export
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: 0 var(--sp-2)
    margin: var(--sp-5) 0 0
    padding: var(--sp-1) var(--sp-1) var(--sp-1) var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface-raised)
    font-size: var(--fs-sm)

    details
      flex-basis: 100%
      padding-bottom: var(--sp-2)
      color: var(--c-muted)

    summary
      width: fit-content
      cursor: pointer

    .reason
      margin: var(--sp-2) var(--sp-2) 0 0
      overflow-wrap: anywhere
      color: var(--c-danger)

  .export-line
    display: flex
    flex: 1 1 0
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-1) var(--sp-2)
    min-width: 0
    min-height: 36px
    margin: 0
    overflow-wrap: anywhere

    .spinner
      flex-shrink: 0
      margin-right: 0

    &.danger
      color: var(--c-danger)

  .export-actions
    display: flex
    flex-shrink: 0
    gap: var(--sp-1)

  .jobs
    display: flex
    flex-direction: column
    gap: var(--sp-3)
    margin: var(--sp-5) 0 0
    padding: 0
    list-style: none

  .export + .jobs
    margin-top: var(--sp-3)

  .confirm
    margin: 0 0 var(--sp-4)
    font-size: var(--fs-sm)

  .actions
    display: flex
    justify-content: flex-end
    gap: var(--sp-2)
</style>
