<script lang="ts">
  import { fetchDepot, type DepotPicture, type Label } from "./api";
  import { stepTab } from "./labels";
  import Modal from "./Modal.svelte";
  import { depotQuery, otherLabels, type Stock } from "./picker";
  import { images, pickThumb, type Pick } from "./view";

  let {
    title,
    room = 1,
    stocks = false,
    labels = [],
    current = "",
    instead,
    onfiles,
    onpaste,
    onpick,
    onclose,
  }: {
    title: string;
    /** How many pictures can be taken. With more than one, several are marked and then put in together. */
    room?: number;
    /** The pictures are offered by tabs: those under the depot's label of the open label's name, of another label's name, and the whole depot. Without, the whole depot. */
    stocks?: boolean;
    /** The labels of the desk, and the id of the open one. */
    labels?: Label[];
    current?: string;
    /** Where the focus goes when the window is gone and what opened it went with it. */
    instead?: () => HTMLElement | null | undefined;
    /** The user wants files from this computer instead; `picks` are the pictures marked so far. */
    onfiles: (picks: Pick[]) => void;
    /** Pictures were pasted while the window is open: they go in as files chosen instead would, after `picks`, the pictures marked so far. One, or all of them where several go in. */
    onpaste: (picks: Pick[], files: File[]) => void;
    onpick: (picks: Pick[]) => void;
    onclose: () => void;
  } = $props();

  type DepotPick = Extract<Pick, { kind: "depot" }>;

  const TABS: { id: Stock; name: string }[] = [
    { id: "same", name: "同ラベル" },
    { id: "other", name: "別ラベル" },
    { id: "depot", name: "depot" },
  ];

  /** The tab that was opened; the first one until one is. */
  let opened = $state<Stock>("same");
  const stock = $derived<Stock>(stocks ? opened : "depot");
  let tabs = $state<HTMLButtonElement[]>([]);
  const others = $derived(otherLabels(labels, current));
  /** The other label that was chosen; the first one until one is. */
  let chosen = $state<string | null>(null);
  const other = $derived(
    others.find((label) => label.id === chosen)?.id ?? others[0]?.id ?? null,
  );
  const query = $derived(depotQuery(stock, current, other));

  let pictures = $state<DepotPicture[] | null>(null);
  let failed = $state(false);
  /** Counts the readings: only the answer to the newest one is shown. */
  let reading = 0;
  let words = $state("");
  /** The pictures marked so far, in the order they were marked. */
  let marked = $state<DepotPick[]>([]);

  const many = $derived(room > 1);

  function place(pick: DepotPick): number {
    return marked.findIndex(
      (other) => other.source === pick.source && other.path === pick.path,
    );
  }

  function choose(pick: DepotPick) {
    if (!many) {
      onpick([pick]);
      return;
    }
    const at = place(pick);
    if (at >= 0) {
      marked.splice(at, 1);
    } else if (marked.length < room) {
      marked.push(pick);
    }
  }

  const shown = $derived(
    (pictures ?? []).filter((picture) => {
      const text = [
        picture.source,
        picture.path,
        picture.title,
        ...picture.labels,
      ]
        .join(" ")
        .toLowerCase();
      return words
        .toLowerCase()
        .split(/\s+/)
        .every((word) => text.includes(word));
    }),
  );

  async function load(asked: string | null) {
    const mine = ++reading;
    failed = false;
    pictures = asked === null ? [] : null;
    if (asked === null) {
      return;
    }
    try {
      const got = await fetchDepot(asked);
      if (mine === reading) {
        pictures = got;
      }
    } catch {
      if (mine === reading) {
        failed = true;
      }
    }
  }

  $effect(() => {
    void load(query);
  });

  /** The arrow keys, Home and End move to another tab, and open it. */
  function step(event: KeyboardEvent, at: number) {
    const to = stepTab(at, TABS.length, event.key);
    if (to === null) {
      return;
    }
    event.preventDefault();
    opened = TABS[to].id;
    tabs[to]?.focus();
  }

  function name(picture: DepotPicture): string {
    return picture.title ?? `${picture.source}/${picture.path}`;
  }

  /** A paste while the window is open, wherever its focus is: the pictures in it go in. A paste without one is left to the browser, which puts words into the filter. */
  function pasted(event: ClipboardEvent) {
    const files = images(event.clipboardData, many);
    if (files.length > 0) {
      event.preventDefault();
      onpaste(marked, files);
    }
  }
</script>

<svelte:window onpaste={pasted} />

<Modal {title} {instead} {onclose} wide>
  {#if stocks}
    <div class="tabs" role="tablist" aria-label="絵の置き場">
      {#each TABS as tab, at (tab.id)}
        <button
          bind:this={tabs[at]}
          class="tab"
          type="button"
          role="tab"
          id={`picker-${tab.id}`}
          aria-selected={stock === tab.id}
          aria-controls="picker-stock"
          tabindex={stock === tab.id ? 0 : -1}
          onclick={() => (opened = tab.id)}
          onkeydown={(event) => step(event, at)}
        >
          {tab.name}
        </button>
      {/each}
    </div>
  {/if}
  <div
    id="picker-stock"
    role={stocks ? "tabpanel" : undefined}
    aria-labelledby={stocks ? `picker-${stock}` : undefined}
  >
    {#if stock === "other" && others.length > 0}
      <label class="other">
        <span>ラベル</span>
        <select
          value={other}
          onchange={(event) => (chosen = event.currentTarget.value)}
        >
          {#each others as label (label.id)}
            <option value={label.id}
              >{label.r18 ? `${label.name}（R18）` : label.name}</option
            >
          {/each}
        </select>
      </label>
    {/if}
    <div class="bar">
      <button
        class="btn"
        type="button"
        title="絵の file を選びます。Ctrl+V で貼った絵も入ります"
        data-autofocus
        onclick={() => onfiles(marked)}
      >
        ファイルから
      </button>
      <input
        type="search"
        placeholder="depot の絵を絞る"
        aria-label="depot の絵を絞る"
        bind:value={words}
      />
      {#if many}
        <button
          class="btn put"
          type="button"
          disabled={marked.length === 0}
          onclick={() => onpick(marked)}
        >
          {marked.length} 枚を入れる
        </button>
      {/if}
    </div>
    {#if stock === "other" && others.length === 0}
      <p class="state">ほかのラベルがありません</p>
    {:else if failed}
      <div class="state-wrap">
        <p class="state error">depot の絵を読み込めませんでした</p>
        <button class="btn" type="button" onclick={() => void load(query)}>
          再試行
        </button>
      </div>
    {:else if !pictures}
      <p class="state">
        <span class="spinner" aria-hidden="true"></span>読み込み中…
      </p>
    {:else if pictures.length === 0 && stock !== "depot"}
      <p class="state">まだありません</p>
    {:else if shown.length === 0}
      <p class="state">絵がありません</p>
    {:else}
      <ul class="grid">
        {#each shown as picture (`${picture.source}/${picture.path}`)}
          {@const pick = {
            kind: "depot",
            source: picture.source,
            path: picture.path,
          } satisfies Pick}
          {@const at = place(pick)}
          <li>
            <button
              type="button"
              title={name(picture)}
              aria-label={name(picture)}
              aria-pressed={many ? at >= 0 : undefined}
              disabled={many && at < 0 && marked.length >= room}
              onclick={() => choose(pick)}
            >
              <img src={pickThumb(pick)} alt="" loading="lazy" />
              {#if at >= 0}
                <span class="order">{at + 1}</span>
              {/if}
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</Modal>

<style lang="sass">
  // The tabs look as the tabs of the labels do: the open one is told by its line and the
  // colour of its name, and no tab is filled.
  .tabs
    display: flex
    margin: 0 0 var(--sp-3)
    box-shadow: inset 0 -1px 0 var(--c-border)

  .tab
    min-height: 40px
    padding: 0 var(--sp-3)
    border: none
    background: transparent
    color: var(--c-muted)
    font-size: var(--fs-md)
    font-weight: 500
    white-space: nowrap
    cursor: pointer

    &:hover
      background: var(--c-hover-1)

    &[aria-selected="true"]
      color: var(--c-on-surface)
      box-shadow: inset 0 -2px 0 var(--c-accent)

    &:focus-visible
      outline-offset: -2px

  // The other label is a name from the labels, so it is a select, as the model is.
  .other
    display: flex
    align-items: center
    gap: var(--sp-2)
    min-width: 0
    margin-bottom: var(--sp-3)

    span
      flex-shrink: 0
      color: var(--c-muted)
      font-size: var(--fs-sm)

    select
      min-width: 0
      max-width: 100%
      padding: var(--sp-1) var(--sp-2)
      border: 1px solid var(--c-border)
      border-radius: var(--radius-sm)
      background: var(--c-surface-raised)
      color: var(--c-on-surface)
      font: inherit
      font-size: var(--fs-sm)
      line-height: 1.6
      text-overflow: ellipsis

  .bar
    display: flex
    flex-wrap: wrap
    gap: var(--sp-2)
    margin-bottom: var(--sp-3)

    .put:not(:disabled)
      border-color: var(--c-accent)
      color: var(--c-accent)

    input
      flex: 1 1 8em
      min-width: 0
      padding: var(--sp-2)
      border: 1px solid var(--c-border)
      border-radius: var(--radius-sm)
      background: var(--c-surface)
      color: var(--c-on-surface)
      font-size: var(--fs-md)

  .grid
    display: grid
    grid-template-columns: repeat(auto-fill, minmax(104px, 1fr))
    gap: var(--sp-2)
    max-height: calc(80dvh - 150px)
    margin: 0
    padding: 2px
    overflow-y: auto
    list-style: none

    button
      position: relative
      display: block
      width: 100%
      aspect-ratio: 16 / 10
      padding: 0
      border: 1px solid var(--c-border)
      border-radius: var(--radius-sm)
      background: var(--c-surface)
      cursor: pointer
      overflow: hidden

      &:hover:not(:disabled)
        border-color: var(--c-accent)

      &[aria-pressed="true"]
        border-color: var(--c-accent)
        outline: 2px solid var(--c-accent)

      &:disabled
        opacity: 0.4
        cursor: default

    .order
      position: absolute
      top: 2px
      left: 2px
      min-width: 20px
      padding: 0 var(--sp-1)
      border-radius: var(--radius-full)
      background: var(--c-accent)
      color: var(--c-surface)
      font-size: var(--fs-xs)
      font-weight: 600
      line-height: 20px
      text-align: center

    img
      width: 100%
      height: 100%
      object-fit: contain
</style>
