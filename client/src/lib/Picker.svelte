<script lang="ts">
  import { fetchDepot, type DepotPicture } from "./api";
  import Modal from "./Modal.svelte";
  import { pickThumb, type Pick } from "./view";

  let {
    title,
    room = 1,
    onfiles,
    onpick,
    onclose,
  }: {
    title: string;
    /** How many pictures can be taken. With more than one, several are marked and then put in together. */
    room?: number;
    /** The user wants files from this computer instead; `picks` are the pictures marked so far. */
    onfiles: (picks: Pick[]) => void;
    onpick: (picks: Pick[]) => void;
    onclose: () => void;
  } = $props();

  type DepotPick = Extract<Pick, { kind: "depot" }>;

  let pictures = $state<DepotPicture[] | null>(null);
  let failed = $state(false);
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

  async function load() {
    failed = false;
    try {
      pictures = await fetchDepot();
    } catch {
      failed = true;
    }
  }

  $effect(() => {
    void load();
  });

  function name(picture: DepotPicture): string {
    return picture.title ?? `${picture.source}/${picture.path}`;
  }
</script>

<Modal {title} {onclose} wide>
  <div class="bar">
    <button
      class="btn"
      type="button"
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
  {#if failed}
    <div class="state-wrap">
      <p class="state error">depot の絵を読み込めませんでした</p>
      <button class="btn" type="button" onclick={() => void load()}>
        再試行
      </button>
    </div>
  {:else if !pictures}
    <p class="state">
      <span class="spinner" aria-hidden="true"></span>読み込み中…
    </p>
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
</Modal>

<style lang="sass">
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
