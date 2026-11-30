<script lang="ts">
  import {
    Refused,
    deleteAsset,
    fetchAssets,
    importAssetUrl,
    type Asset,
    type Label,
  } from "./api";
  import Icon from "./Icon.svelte";
  import { stepTab } from "./labels";
  import Modal from "./Modal.svelte";
  import { assetsQuery, otherLabels, type Stock } from "./picker";
  import { imageUrls, images, pickThumb, type Pick } from "./view";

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
    /** The pictures are offered by tabs: those under the open label, another label, and the whole library. Without, the whole library. */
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

  type AssetPick = Extract<Pick, { kind: "asset" }>;

  const TABS: { id: Stock; name: string }[] = [
    { id: "same", name: "同ラベル" },
    { id: "other", name: "別ラベル" },
    { id: "all", name: "すべて" },
  ];

  /** The tab that was opened; the first one until one is. */
  let opened = $state<Stock>("same");
  const stock = $derived<Stock>(stocks ? opened : "all");
  let tabs = $state<HTMLButtonElement[]>([]);
  const others = $derived(otherLabels(labels, current));
  const labelNames = $derived(new Map(labels.map((l) => [l.id, l.name])));
  /** The other label that was chosen; the first one until one is. */
  let chosen = $state<string | null>(null);
  const other = $derived(
    others.find((label) => label.id === chosen)?.id ?? others[0]?.id ?? null,
  );
  const query = $derived(assetsQuery(stock, current, other));

  let assets = $state<Asset[] | null>(null);
  let failed = $state(false);
  /** Counts the readings: only the answer to the newest one is shown. */
  let reading = 0;
  let words = $state("");
  let urlInput = $state("");
  let urlEl = $state<HTMLInputElement | undefined>();
  let importing = $state(false);
  let importError = $state<string | null>(null);
  let dragOver = $state(false);
  /** The pictures marked so far, in the order they were marked. */
  let marked = $state<AssetPick[]>([]);

  const many = $derived(room > 1);

  async function importUrls(urls: string[]) {
    if (importing || urls.length === 0) {
      return;
    }
    importing = true;
    importError = null;
    const targetLabel = current || undefined;
    const limit = many ? Math.max(0, room - marked.length) : 1;
    const todo = urls.slice(0, Math.max(1, limit));
    const added: AssetPick[] = [];
    try {
      for (const raw of todo) {
        const asset = await importAssetUrl(raw, targetLabel);
        const pick: AssetPick = {
          kind: "asset",
          id: asset.id,
          name: asset.name,
        };
        added.push(pick);
        if (assets) {
          assets = [asset, ...assets.filter((one) => one.id !== asset.id)];
        }
      }
      urlInput = "";
      if (added.length === 0) {
        return;
      }
      if (!many) {
        onpick([added[0]]);
        return;
      }
      for (const pick of added) {
        if (place(pick) < 0 && marked.length < room) {
          marked.push(pick);
        }
      }
    } catch (error) {
      importError =
        error instanceof Refused && error.message
          ? `URL から取り込めませんでした（${error.message}）`
          : "画像 URL を取り込めませんでした";
    } finally {
      importing = false;
    }
  }

  function submitUrl(event: SubmitEvent) {
    event.preventDefault();
    const trimmed = urlInput.trim();
    if (!trimmed) {
      return;
    }
    void importUrls([trimmed]);
  }

  function place(pick: AssetPick): number {
    return marked.findIndex((other) => other.id === pick.id);
  }

  function choose(pick: AssetPick) {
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

  async function removeAsset(asset: Asset) {
    try {
      await deleteAsset(asset.id);
      assets = (assets ?? []).filter((one) => one.id !== asset.id);
      const at = marked.findIndex((one) => one.id === asset.id);
      if (at >= 0) {
        marked.splice(at, 1);
      }
    } catch {
      failed = true;
    }
  }

  const shown = $derived(
    (assets ?? []).filter((asset) => {
      const text = [
        asset.name,
        asset.file,
        ...asset.labels.map((id) => labelNames.get(id) ?? id),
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
    assets = asked === null ? [] : null;
    if (asked === null) {
      return;
    }
    try {
      const got = await fetchAssets(asked);
      if (mine === reading) {
        assets = got;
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

  /** A paste while the window is open, wherever its focus is: the pictures or image URLs in it go in. A plain text paste is left to the browser. */
  function pasted(event: ClipboardEvent) {
    const files = images(event.clipboardData, many);
    if (files.length > 0) {
      event.preventDefault();
      onpaste(marked, files);
      return;
    }
    if (event.target === urlEl) {
      return;
    }
    const urls = imageUrls(event.clipboardData, many);
    if (urls.length > 0) {
      event.preventDefault();
      void importUrls(urls);
    }
  }

  function ondrop(event: DragEvent) {
    event.preventDefault();
    dragOver = false;
    const files = images(event.dataTransfer, many);
    if (files.length > 0) {
      onpaste(marked, files);
      return;
    }
    const urls = imageUrls(event.dataTransfer, many);
    if (urls.length > 0) {
      void importUrls(urls);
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
    class:drag-over={dragOver}
    role={stocks ? "tabpanel" : undefined}
    aria-labelledby={stocks ? `picker-${stock}` : undefined}
    ondragover={(event) => {
      event.preventDefault();
      dragOver = true;
    }}
    ondragleave={() => (dragOver = false)}
    {ondrop}
  >
    {#if stock === "other" && others.length > 0}
      <label class="other">
        <span>ラベル</span>
        <select
          value={other}
          onchange={(event) => (chosen = event.currentTarget.value)}
        >
          {#each others as label (label.id)}
            <option value={label.id}>{label.name}</option>
          {/each}
        </select>
      </label>
    {/if}
    <div class="bar">
      <button
        class="btn"
        type="button"
        title="絵の file を選びます。Ctrl+V で貼った絵や URL、depot からのドラッグ＆ドロップでも入ります"
        data-autofocus
        onclick={() => onfiles(marked)}
      >
        ファイルから
      </button>
      <input
        type="search"
        placeholder="素材を絞る"
        aria-label="素材を絞る"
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
    <form class="url-bar" onsubmit={submitUrl}>
      <input
        bind:this={urlEl}
        type="url"
        placeholder="画像 URL（depot の URL も可）を貼り付け・または別タブから画像をドロップ"
        aria-label="画像 URL"
        bind:value={urlInput}
        disabled={importing}
      />
      <button
        class="btn"
        type="submit"
        disabled={importing || !urlInput.trim()}
      >
        {importing ? "取込中…" : "URL 追加"}
      </button>
    </form>
    {#if importError}
      <p class="import-error" role="alert">{importError}</p>
    {/if}
    {#if stock === "other" && others.length === 0}
      <p class="state">ほかのラベルがありません</p>
    {:else if failed}
      <div class="state-wrap">
        <p class="state error">素材を読み込めませんでした</p>
        <button class="btn" type="button" onclick={() => void load(query)}>
          再試行
        </button>
      </div>
    {:else if !assets}
      <p class="state">
        <span class="spinner" aria-hidden="true"></span>読み込み中…
      </p>
    {:else if assets.length === 0 && stock !== "all"}
      <p class="state">まだありません</p>
    {:else if shown.length === 0}
      <p class="state">絵がありません</p>
    {:else}
      <ul class="grid">
        {#each shown as asset (asset.id)}
          {@const pick = {
            kind: "asset",
            id: asset.id,
            name: asset.name,
          } satisfies Pick}
          {@const at = place(pick)}
          <li>
            <button
              class="card"
              type="button"
              title={asset.name}
              aria-label={asset.name}
              aria-pressed={many ? at >= 0 : undefined}
              disabled={many && at < 0 && marked.length >= room}
              onclick={() => choose(pick)}
            >
              <img src={pickThumb(pick)} alt="" loading="lazy" />
              {#if at >= 0}
                <span class="order">{at + 1}</span>
              {/if}
            </button>
            <button
              class="remove"
              type="button"
              title="素材から消す"
              aria-label={`${asset.name}を素材から消す`}
              onclick={() => void removeAsset(asset)}
            >
              <Icon name="x" />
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

  .url-bar
    display: flex
    gap: var(--sp-2)
    margin-bottom: var(--sp-3)

    input
      flex: 1 1 0
      min-width: 0
      padding: var(--sp-1) var(--sp-2)
      border: 1px solid var(--c-border)
      border-radius: var(--radius-sm)
      background: var(--c-surface)
      color: var(--c-on-surface)
      font-size: var(--fs-sm)

      &::placeholder
        color: var(--c-muted)

    .btn
      flex-shrink: 0
      padding: var(--sp-1) var(--sp-3)
      font-size: var(--fs-sm)

  .import-error
    margin: 0 0 var(--sp-2)
    padding: var(--sp-1) var(--sp-2)
    border-radius: var(--radius-sm)
    background: var(--c-danger-subtle)
    color: var(--c-danger)
    font-size: var(--fs-sm)

  #picker-stock.drag-over
    outline: 2px dashed var(--c-accent)
    outline-offset: 4px
    border-radius: var(--radius-sm)

  .grid
    display: grid
    grid-template-columns: repeat(auto-fill, minmax(104px, 1fr))
    gap: var(--sp-2)
    max-height: calc(80dvh - 150px)
    margin: 0
    padding: 2px
    overflow-y: auto
    list-style: none

    li
      position: relative

      &:hover .remove, &:focus-within .remove
        opacity: 1

    .card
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

    .remove
      position: absolute
      top: 2px
      right: 2px
      display: inline-flex
      align-items: center
      justify-content: center
      width: 22px
      height: 22px
      padding: 0
      border: 1px solid var(--c-border)
      border-radius: var(--radius-full)
      background: var(--c-surface-raised)
      color: var(--c-muted)
      opacity: 0
      cursor: pointer
      transition: opacity 0.12s ease

      &:hover
        color: var(--c-danger)
        border-color: var(--c-danger)

      :global(.icon)
        width: 12px
        height: 12px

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
