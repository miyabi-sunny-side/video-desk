<script lang="ts">
  import Icon from "./Icon.svelte";
  import { imageUrls, images, pickThumb, type Pick } from "./view";

  let {
    id,
    label,
    hint,
    pick,
    onchoose,
    onfiles,
    onurls,
    onclear,
    many = false,
  }: {
    /** Names the slot on the page: the focus is put back on its button when the picture in it changes. */
    id: string;
    label: string;
    /** What the picture does to the video, shown on hover. */
    hint: string;
    pick: Pick | null;
    /** The user wants to choose a picture for this slot. */
    onchoose: () => void;
    /** Pictures were dropped or pasted onto the slot: one, or all of them when the slot takes `many`. */
    onfiles: (files: File[]) => void;
    /** Remote image or depot URLs were dropped or pasted onto the slot. */
    onurls?: (urls: string[]) => void;
    onclear: () => void;
    /** The slot takes every picture handed to it at once. */
    many?: boolean;
  } = $props();

  let over = $state(false);

  function ondrop(event: DragEvent) {
    event.preventDefault();
    over = false;
    const files = images(event.dataTransfer, many);
    if (files.length > 0) {
      onfiles(files);
      return;
    }
    const urls = imageUrls(event.dataTransfer, many);
    if (urls.length > 0) {
      onurls?.(urls);
    }
  }

  function ondragover(event: DragEvent) {
    event.preventDefault();
    over = true;
  }

  function onpaste(event: ClipboardEvent) {
    const files = images(event.clipboardData, many);
    if (files.length > 0) {
      event.preventDefault();
      onfiles(files);
      return;
    }
    const urls = imageUrls(event.clipboardData, many);
    if (urls.length > 0) {
      event.preventDefault();
      onurls?.(urls);
    }
  }
</script>

<div
  {id}
  class="slot"
  class:over
  role="group"
  aria-label={label}
  {ondrop}
  {ondragover}
  ondragleave={() => (over = false)}
  {onpaste}
>
  {#if pick}
    <!-- a picture that is no longer there keeps its place: chosen again, or taken off -->
    <button
      class="choose filled"
      type="button"
      title={hint}
      aria-label={pick.kind === "gone"
        ? `${label}を選び直す`
        : `${label}を替える`}
      onclick={onchoose}
    >
      {#if pick.kind === "gone"}
        <span class="lost">
          <Icon name="alert-triangle" />
          <span>無くなりました</span>
        </span>
      {:else}
        <img src={pickThumb(pick)} alt="" />
      {/if}
      <span class="name">{label}</span>
    </button>
    <button
      class="icon-btn remove"
      type="button"
      aria-label={`${label}を外す`}
      title="外す"
      onclick={onclear}
    >
      <Icon name="x" />
    </button>
  {:else}
    <button class="choose" type="button" title={hint} onclick={onchoose}>
      <Icon name="plus" />
      <span class="name">{label}</span>
    </button>
  {/if}
</div>

<style lang="sass">
  .slot
    position: relative
    aspect-ratio: 16 / 10
    min-width: 0
    border: 1px dashed var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface)

  .slot.over
    border-color: var(--c-accent)
    background: var(--c-accent-subtle)

  .slot:has(.filled)
    border-style: solid

  .choose
    display: flex
    flex-direction: column
    align-items: center
    justify-content: center
    gap: var(--sp-1)
    width: 100%
    height: 100%
    padding: var(--sp-1)
    border: none
    border-radius: var(--radius-md)
    background: transparent
    color: var(--c-muted)
    font-size: var(--fs-sm)
    cursor: pointer
    overflow: hidden

    &:hover
      background: var(--c-hover-1)

  .choose.filled
    position: relative
    padding: 0

    img
      width: 100%
      height: 100%
      object-fit: contain

    .lost
      display: flex
      flex-direction: column
      align-items: center
      gap: var(--sp-1)
      max-width: 100%
      // clear of the name below it: the block is centred in what the name leaves
      margin-bottom: 20px
      padding: 0 var(--sp-2)
      color: var(--c-danger)
      font-size: var(--fs-sm)
      line-height: 1.3
      text-align: center
      overflow-wrap: anywhere

    .name
      position: absolute
      left: 0
      bottom: 0
      padding: 0 var(--sp-2)
      border-top-right-radius: var(--radius-sm)
      background: var(--c-scrim)
      color: #fff
      font-size: var(--fs-xs)
      line-height: 20px

  .remove
    position: absolute
    top: 2px
    right: 2px
    width: 28px
    height: 28px
    background: var(--c-scrim)
    color: #fff

    &:hover
      background: var(--c-danger)
</style>
