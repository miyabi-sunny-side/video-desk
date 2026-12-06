<script lang="ts">
  import { untrack } from "svelte";

  import {
    Refused,
    deleteAsset,
    fetchAssets,
    fetchAlbum,
    fetchCharacters,
    fetchDeskLabels,
    fetchShelf,
    importAssetUrl,
    importFromImageDesk,
    type Asset,
    type DeskAlbumPicture,
    type DeskCharacter,
    type DeskFinal,
    type DeskLabel,
    type Label,
  } from "./api";
  import Deposit from "./Deposit.svelte";
  import Icon from "./Icon.svelte";
  import { stepTab } from "./labels";
  import Modal from "./Modal.svelte";
  import {
    assetsQuery,
    characterFit,
    deskTrouble,
    finalName,
    madeName,
    moreFinals,
    otherLabels,
    stockTabs,
    type Stock,
  } from "./picker";
  import { imageUrls, images, pickThumb, type Pick } from "./view";

  let {
    title,
    room = 1,
    stocks = false,
    labels = [],
    current = "",
    imageDesk = false,
    firstStock,
    refsHeld = 0,
    refsMost = room,
    instead,
    onfiles,
    onpaste,
    onpick,
    oncharacter,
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
    /** Whether image-desk is configured: its finished pictures are offered in a tab of their own, and its characters where `oncharacter` takes them. */
    imageDesk?: boolean;
    /** The tab the window opens on, where it has one; else the first. */
    firstStock?: Stock;
    /** How many reference pictures the slots hold now, and how many they take: where a character goes. */
    refsHeld?: number;
    refsMost?: number;
    /** Where the focus goes when the window is gone and what opened it went with it. */
    instead?: () => HTMLElement | null | undefined;
    /** The user wants files from this computer instead; `picks` are the pictures marked so far. */
    onfiles: (picks: Pick[]) => void;
    /** Pictures were pasted while the window is open: they go in as files chosen instead would, after `picks`, the pictures marked so far. One, or all of them where several go in. */
    onpaste: (picks: Pick[], files: File[]) => void;
    onpick: (picks: Pick[]) => void;
    /** A character of image-desk was chosen: its pictures that fit, in their order, go after the reference pictures there or in their place (`replace`); `left` of them did not fit. */
    oncharacter?: (picks: Pick[], replace: boolean, left: number) => void;
    onclose: () => void;
  } = $props();

  type AssetPick = Extract<Pick, { kind: "asset" }>;

  const TABS = $derived(
    stockTabs(stocks, imageDesk).filter(
      (tab) => tab.id !== "characters" || oncharacter !== undefined,
    ),
  );

  /** The tab that was opened; the first one until one is. */
  let opened = $state<Stock | null>(null);
  const stock = $derived<Stock>(
    TABS.find((tab) => tab.id === (opened ?? firstStock))?.id ??
      (stocks ? "same" : "all"),
  );
  /** Whether the open tab lists the local asset library: the others list image-desk's. */
  const library = $derived(stock !== "finals" && stock !== "characters");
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

  /** The asset being handed in to image-desk's inbox. */
  let depositing = $state<Asset | null>(null);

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

  /** Whether `texts` hold every word of the filter. */
  function wanted(texts: string[]): boolean {
    const text = texts.join(" ").toLowerCase();
    return words
      .toLowerCase()
      .split(/\s+/)
      .every((word) => text.includes(word));
  }

  const shown = $derived(
    (assets ?? []).filter((asset) =>
      wanted([
        asset.name,
        asset.file,
        ...asset.labels.map((id) => labelNames.get(id) ?? id),
      ]),
    ),
  );

  /** Where image-desk's finished pictures are chosen from: its album, by its labels, or the whole shelf. `null` until its labels are read. */
  let source = $state<"album" | "shelf" | null>(null);
  /** image-desk's labels, how many pictures its album holds, and the labels chosen (every one is borne). */
  let deskLabels = $state<DeskLabel[]>([]);
  let albumCount = $state(0);
  let chosenLabels = $state<number[]>([]);
  /** image-desk is of a version before the album: its shelf alone is offered. */
  let outdated = $state(false);
  /** image-desk's finished pictures read so far, newest first, and where the next page begins: the picture before which on the shelf, how many are read of the album. */
  let shelf = $state<(DeskFinal | DeskAlbumPicture)[] | null>(null);
  let next = $state<number | null>(null);
  /** Counts the readings of image-desk's pictures: only the answer to the newest one is shown. */
  let deskReading = 0;
  let readingMore = $state(false);
  let shelfTrouble = $state<{ text: string; detail: string } | null>(null);
  let shelfAsked = false;
  let characters = $state<DeskCharacter[] | null>(null);
  let charactersTrouble = $state<{ text: string; detail: string } | null>(null);
  let charactersAsked = false;
  /** What is being copied from image-desk (`final:<id>` or `character:<id>`), and why the last copy failed. */
  let taking = $state<string | null>(null);
  let takeTrouble = $state<{ text: string; detail: string } | null>(null);
  /** The assets image-desk's finished pictures were copied to, by their id there. */
  let copied = $state<Record<number, AssetPick>>({});
  /** How a character goes in, as chosen: after the reference pictures there, or in their place. */
  let how = $state<"add" | "replace" | null>(null);
  /** Whether the slots are full: a character can only take the place of the pictures there. */
  const full = $derived(refsHeld >= refsMost);
  const replace = $derived(full || how === "replace");

  const shownFinals = $derived(
    (shelf ?? []).filter((final) =>
      wanted([
        finalName(final),
        ...("labels" in final ? final.labels.map((label) => label.name) : []),
      ]),
    ),
  );
  const shownCharacters = $derived(
    (characters ?? []).filter((character) =>
      wanted([
        character.name,
        character.reading ?? "",
        ...character.pictures.map((picture) => picture.role),
      ]),
    ),
  );

  /** Reads image-desk's labels, and with them where its pictures are chosen from: the album, while it holds any, else the shelf; the shelf alone for an image-desk without an album. Then the first page. */
  async function openDesk() {
    shelfAsked = true;
    shelfTrouble = null;
    try {
      const got = await fetchDeskLabels();
      deskLabels = got.labels;
      albumCount = got.album;
      source = got.album > 0 ? "album" : "shelf";
    } catch (error) {
      if (!(
        error instanceof Refused && error.error === "image_desk_outdated"
      )) {
        shelfTrouble = deskTrouble(error);
        return;
      }
      outdated = true;
      source = "shelf";
    }
    await readShelf(null);
  }

  /** Reads a page of image-desk's pictures, after those shown, or with `null` the first: of the album, by the labels chosen, or of the shelf. */
  async function readShelf(from: number | null) {
    const mine = ++deskReading;
    shelfTrouble = null;
    readingMore = from !== null;
    try {
      let got: (DeskFinal | DeskAlbumPicture)[];
      let after: number | null;
      if (source === "album") {
        const page = await fetchAlbum(chosenLabels, from ?? 0);
        got = page.pictures;
        const read = page.offset + page.pictures.length;
        after = read < page.total ? read : null;
      } else {
        const page = await fetchShelf(from);
        got = page.finals;
        after = page.next;
      }
      if (mine === deskReading) {
        shelf = from === null ? got : moreFinals(shelf ?? [], got);
        next = after;
      }
    } catch (error) {
      if (mine === deskReading) {
        shelfTrouble = deskTrouble(error);
      }
    } finally {
      if (mine === deskReading) {
        readingMore = false;
      }
    }
  }

  /** Chooses where image-desk's pictures come from, or a label to narrow the album by (chosen again, it is let go of), and reads them anew. */
  function narrowDesk(to: "album" | "shelf", label?: number) {
    source = to;
    if (label !== undefined) {
      chosenLabels = chosenLabels.includes(label)
        ? chosenLabels.filter((one) => one !== label)
        : [...chosenLabels, label];
    }
    shelf = null;
    next = null;
    void readShelf(null);
  }

  async function readCharacters() {
    charactersAsked = true;
    charactersTrouble = null;
    characters = null;
    try {
      characters = await fetchCharacters();
    } catch (error) {
      charactersTrouble = deskTrouble(error);
    }
  }

  // image-desk is asked once its tab is first opened
  $effect(() => {
    if (stock === "finals" && !untrack(() => shelfAsked)) {
      void openDesk();
    }
    if (stock === "characters" && !untrack(() => charactersAsked)) {
      void readCharacters();
    }
  });

  /** The place among the marked pictures of the asset a finished picture was copied to; -1 while it is not marked. */
  function deskPlace(final: DeskFinal): number {
    const copy = copied[final.id];
    return copy === undefined
      ? -1
      : marked.findIndex((pick) => pick.id === copy.id);
  }

  /** Copies a finished picture of image-desk into the library and takes it: at once where one picture goes, else it is marked (or unmarked, when it was). */
  async function takeFinal(final: DeskFinal) {
    const at = deskPlace(final);
    if (many && at >= 0) {
      marked.splice(at, 1);
      return;
    }
    const copy = copied[final.id];
    if (many && copy !== undefined) {
      if (marked.length < room) {
        marked.push(copy);
      }
      return;
    }
    if (taking !== null) {
      return;
    }
    taking = `final:${final.id}`;
    takeTrouble = null;
    try {
      const [asset] = await importFromImageDesk(
        [final.id],
        current || undefined,
      );
      const pick: AssetPick = { kind: "asset", id: asset.id, name: asset.name };
      copied[final.id] = pick;
      if (!many) {
        onpick([pick]);
      } else if (place(pick) < 0 && marked.length < room) {
        marked.push(pick);
      }
    } catch (error) {
      takeTrouble = deskTrouble(error);
    } finally {
      taking = null;
    }
  }

  /** Copies the pictures of a character that fit into the library, and hands them in. */
  async function takeCharacter(character: DeskCharacter) {
    const count = character.pictures.length;
    const fit = characterFit(count, refsHeld, refsMost, replace);
    if (fit === 0 || taking !== null || !oncharacter) {
      return;
    }
    taking = `character:${character.id}`;
    takeTrouble = null;
    try {
      const assets = await importFromImageDesk(
        character.pictures.slice(0, fit).map((picture) => picture.id),
        current || undefined,
      );
      oncharacter(
        assets.map((asset) => ({
          kind: "asset",
          id: asset.id,
          name: asset.name,
        })),
        replace,
        count - fit,
      );
    } catch (error) {
      takeTrouble = deskTrouble(error);
    } finally {
      taking = null;
    }
  }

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

{#snippet trouble(
  said: { text: string; detail: string },
  again: (() => void) | null,
)}
  <div class="state-wrap" role="alert">
    <p class="state error">{said.text}</p>
    {#if again}
      <button class="btn" type="button" onclick={again}>再試行</button>
    {/if}
    {#if said.detail}
      <details class="detail">
        <summary>詳しく</summary>
        <p>{said.detail}</p>
      </details>
    {/if}
  </div>
{/snippet}

<Modal {title} {instead} {onclose} wide>
  {#if TABS.length > 0}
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
    role={TABS.length > 0 ? "tabpanel" : undefined}
    aria-labelledby={TABS.length > 0 ? `picker-${stock}` : undefined}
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
    {#if !library && takeTrouble}
      {@render trouble(takeTrouble, null)}
    {/if}
    {#if stock === "finals"}
      {#if source !== null}
        <div class="desk-from" role="group" aria-label="完成画像の絞り込み">
          {#if !outdated}
            <button
              class="chip"
              type="button"
              aria-pressed={source === "album"}
              onclick={() => narrowDesk("album")}
            >
              アルバム <span class="count">{albumCount}</span>
            </button>
          {/if}
          <button
            class="chip"
            type="button"
            aria-pressed={source === "shelf"}
            onclick={() => narrowDesk("shelf")}
          >
            棚のすべて
          </button>
          {#if source === "album"}
            {#each deskLabels as label (label.id)}
              <button
                class="chip label"
                type="button"
                title={label.reading ?? undefined}
                aria-pressed={chosenLabels.includes(label.id)}
                onclick={() => narrowDesk("album", label.id)}
              >
                {label.name} <span class="count">{label.count}</span>
              </button>
            {/each}
          {/if}
        </div>
        {#if outdated}
          <p class="note">この image-desk にはアルバムがありません（古い版）</p>
        {/if}
      {/if}
      {#if shelf === null && shelfTrouble}
        {@render trouble(shelfTrouble, () =>
          source === null ? void openDesk() : void readShelf(null),
        )}
      {:else if shelf === null}
        <p class="state">
          <span class="spinner" aria-hidden="true"></span>読み込み中…
        </p>
      {:else if shelf.length === 0}
        <p class="state">
          {source === "album"
            ? chosenLabels.length > 0
              ? "このラベルの絵はありません"
              : "アルバムに絵がありません"
            : "完成画像がありません"}
        </p>
      {:else}
        {#if shownFinals.length === 0}
          <p class="state">絵がありません</p>
        {:else}
          <ul class="grid">
            {#each shownFinals as final (final.id)}
              {@const at = deskPlace(final)}
              {@const name = finalName(final)}
              <li>
                <button
                  class="card"
                  type="button"
                  title={name}
                  aria-label={name}
                  aria-pressed={many ? at >= 0 : undefined}
                  aria-busy={taking === `final:${final.id}`}
                  disabled={many && at < 0 && marked.length >= room}
                  onclick={() => void takeFinal(final)}
                >
                  <img src={final.small} alt="" loading="lazy" />
                  {#if at >= 0}
                    <span class="order">{at + 1}</span>
                  {/if}
                  <span class="made">{madeName(final.kind)}</span>
                </button>
              </li>
            {/each}
          </ul>
        {/if}
        {#if shelfTrouble}
          {@render trouble(shelfTrouble, () => void readShelf(next))}
        {:else if next !== null}
          <button
            class="btn more"
            type="button"
            disabled={readingMore}
            onclick={() => void readShelf(next)}
          >
            {readingMore ? "読み込み中…" : "続きを読み込む"}
          </button>
        {/if}
      {/if}
    {:else if stock === "characters"}
      {#if charactersTrouble}
        {@render trouble(charactersTrouble, () => void readCharacters())}
      {:else if characters === null}
        <p class="state">
          <span class="spinner" aria-hidden="true"></span>読み込み中…
        </p>
      {:else if characters.length === 0}
        <p class="state">キャラクターがありません</p>
      {:else}
        {#if refsHeld > 0}
          <fieldset class="how">
            <legend>今の {refsHeld} 枚に</legend>
            <label>
              <input
                type="radio"
                name="picker-how"
                checked={!replace}
                disabled={full}
                onchange={() => (how = "add")}
              />
              続きに足す
            </label>
            <label>
              <input
                type="radio"
                name="picker-how"
                checked={replace}
                onchange={() => (how = "replace")}
              />
              置き換える
            </label>
          </fieldset>
        {/if}
        {#if shownCharacters.length === 0}
          <p class="state">キャラクターがありません</p>
        {:else}
          <ul class="characters">
            {#each shownCharacters as character (character.id)}
              {@const count = character.pictures.length}
              {@const fit = characterFit(count, refsHeld, refsMost, replace)}
              <li>
                <button
                  class="character"
                  type="button"
                  title={character.reading ?? undefined}
                  aria-busy={taking === `character:${character.id}`}
                  disabled={fit === 0 || taking !== null}
                  onclick={() => void takeCharacter(character)}
                >
                  <span class="who">
                    <span class="name">{character.name}</span>
                    <span class="count">
                      {fit < count
                        ? `${count} 枚中 ${fit} 枚が入ります`
                        : `${count} 枚`}
                    </span>
                  </span>
                  <span class="held">
                    {#each character.pictures as picture, at (picture.id)}
                      <span class="one" class:out={at >= fit}>
                        <img src={picture.small} alt="" loading="lazy" />
                        <span class="role">{picture.role}</span>
                      </span>
                    {/each}
                  </span>
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      {/if}
    {:else if stock === "other" && others.length === 0}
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
            {#if imageDesk}
              <button
                class="deposit"
                type="button"
                title="image-desk へ預ける"
                aria-label={`${asset.name}を image-desk へ預ける`}
                onclick={() => (depositing = asset)}
              >
                <Icon name="corner-up-right" />
              </button>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</Modal>

{#if depositing}
  <Deposit
    handed={{ asset: depositing.id }}
    preview={pickThumb({
      kind: "asset",
      id: depositing.id,
      name: depositing.name,
    })}
    what={depositing.name}
    onclose={() => (depositing = null)}
  />
{/if}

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

  .detail
    flex-basis: 100%
    color: var(--c-muted)
    font-size: var(--fs-sm)

    summary
      cursor: pointer

    p
      margin: var(--sp-1) 0 0
      overflow-wrap: anywhere

  .more
    display: block
    margin: var(--sp-3) auto 0

  // Where image-desk's pictures come from, and the labels the album is narrowed by: chips in
  // one row that wraps, the chosen ones pressed.
  .desk-from
    display: flex
    flex-wrap: wrap
    gap: var(--sp-1)
    margin-bottom: var(--sp-2)

    .chip
      display: inline-flex
      align-items: center
      gap: var(--sp-1)
      padding: 2px var(--sp-2)
      border: 1px solid var(--c-border)
      border-radius: var(--radius-full)
      background: var(--c-surface)
      color: var(--c-on-surface)
      font: inherit
      font-size: var(--fs-sm)
      cursor: pointer

      &:hover
        background: var(--c-hover-1)

      &[aria-pressed="true"]
        border-color: var(--c-accent)
        background: var(--c-accent-subtle)

    .count
      color: var(--c-muted)
      font-size: var(--fs-xs)

  .note
    margin: 0 0 var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-sm)

  // How a character goes in: two radios in one row, the slots that are there named first.
  .how
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-1) var(--sp-3)
    margin: 0 0 var(--sp-3)
    padding: 0
    border: none
    font-size: var(--fs-sm)

    legend
      float: left
      margin-right: var(--sp-1)
      padding: 0
      color: var(--c-muted)

    label
      display: inline-flex
      align-items: center
      gap: var(--sp-1)
      cursor: pointer

      &:has(input:disabled)
        color: var(--c-muted)
        cursor: default

  // A character is one button: its name and how many of its pictures go in, then its
  // pictures in their order, each with its role; those that do not fit are faint.
  .characters
    display: grid
    gap: var(--sp-2)
    max-height: calc(80dvh - 190px)
    margin: 0
    padding: 2px
    overflow-y: auto
    list-style: none

    .character
      display: block
      width: 100%
      padding: var(--sp-2)
      border: 1px solid var(--c-border)
      border-radius: var(--radius-md)
      background: var(--c-surface)
      color: var(--c-on-surface)
      font: inherit
      text-align: left
      cursor: pointer

      &:hover:not(:disabled)
        border-color: var(--c-accent)

      &:disabled
        opacity: 0.5
        cursor: default

      &[aria-busy="true"]
        border-color: var(--c-accent)

    .who
      display: flex
      flex-wrap: wrap
      align-items: baseline
      gap: var(--sp-1) var(--sp-2)
      margin-bottom: var(--sp-2)

    .name
      font-size: var(--fs-md)
      font-weight: 500
      overflow-wrap: anywhere

    .count
      color: var(--c-muted)
      font-size: var(--fs-sm)

    .held
      display: flex
      flex-wrap: wrap
      gap: var(--sp-1)

    .one
      display: flex
      flex-direction: column
      gap: 2px
      width: 64px

      &.out
        opacity: 0.35

      img
        width: 64px
        height: 64px
        border-radius: var(--radius-sm)
        background: var(--c-surface-raised)
        object-fit: contain

    .role
      overflow: hidden
      color: var(--c-muted)
      font-size: var(--fs-xs)
      line-height: 1.4
      text-overflow: ellipsis
      white-space: nowrap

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

      &:hover .remove, &:focus-within .remove, &:hover .deposit, &:focus-within .deposit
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

    // hands the asset in to image-desk: at the other top corner, shown as the one that removes it
    .deposit
      position: absolute
      top: 2px
      left: 2px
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
        color: var(--c-accent)
        border-color: var(--c-accent)

      :global(.icon)
        width: 12px
        height: 12px

    .made
      position: absolute
      bottom: 2px
      left: 2px
      padding: 0 var(--sp-1)
      border-radius: var(--radius-full)
      background: var(--c-surface-raised)
      color: var(--c-muted)
      font-size: var(--fs-xs)
      line-height: 18px

    .card[aria-busy="true"]
      border-color: var(--c-accent)
      opacity: 0.6

    .order
      position: absolute
      top: 2px
      left: 2px
      min-width: 20px
      padding: 0 var(--sp-1)
      border-radius: var(--radius-full)
      background: var(--c-accent)
      color: var(--c-on-accent)
      font-size: var(--fs-xs)
      font-weight: 600
      font-variant-numeric: tabular-nums
      line-height: 20px
      text-align: center

    img
      width: 100%
      height: 100%
      object-fit: contain
</style>
