<script lang="ts">
  import { fetchDepot, type DepotPicture } from "./api";
  import Modal from "./Modal.svelte";
  import { pickThumb, type Pick } from "./view";

  let {
    title,
    onfiles,
    onpick,
    onclose,
  }: {
    title: string;
    /** The user wants a file from this computer instead. */
    onfiles: () => void;
    onpick: (pick: Pick) => void;
    onclose: () => void;
  } = $props();

  let pictures = $state<DepotPicture[] | null>(null);
  let failed = $state(false);
  let words = $state("");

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
    <button class="btn" type="button" data-autofocus onclick={onfiles}>
      ファイルから
    </button>
    <input
      type="search"
      placeholder="depot の絵を絞る"
      aria-label="depot の絵を絞る"
      bind:value={words}
    />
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
        <li>
          <button
            type="button"
            title={name(picture)}
            aria-label={name(picture)}
            onclick={() => onpick(pick)}
          >
            <img src={pickThumb(pick)} alt="" loading="lazy" />
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</Modal>

<style lang="sass">
  .bar
    display: flex
    gap: var(--sp-2)
    margin-bottom: var(--sp-3)

    input
      flex: 1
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
      display: block
      width: 100%
      aspect-ratio: 16 / 10
      padding: 0
      border: 1px solid var(--c-border)
      border-radius: var(--radius-sm)
      background: var(--c-surface)
      cursor: pointer
      overflow: hidden

      &:hover
        border-color: var(--c-accent)

    img
      width: 100%
      height: 100%
      object-fit: contain
</style>
