<script lang="ts">
  import Icon from "./Icon.svelte";
  import { pickThumb, type Pick } from "./view";

  let {
    label,
    hint,
    pick,
    onchoose,
    onfile,
    onclear,
  }: {
    label: string;
    /** What the picture does to the video, shown on hover. */
    hint: string;
    pick: Pick | null;
    /** The user wants to choose a picture for this slot. */
    onchoose: () => void;
    /** A file was dropped or pasted onto the slot. */
    onfile: (file: File) => void;
    onclear: () => void;
  } = $props();

  let over = $state(false);

  function image(list: DataTransfer | null): File | undefined {
    return Array.from(list?.files ?? []).find((file) =>
      file.type.startsWith("image/"),
    );
  }

  function ondrop(event: DragEvent) {
    event.preventDefault();
    over = false;
    const file = image(event.dataTransfer);
    if (file) {
      onfile(file);
    }
  }

  function ondragover(event: DragEvent) {
    event.preventDefault();
    over = true;
  }

  function onpaste(event: ClipboardEvent) {
    const file = image(event.clipboardData);
    if (file) {
      event.preventDefault();
      onfile(file);
    }
  }
</script>

<div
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
    <button
      class="choose filled"
      type="button"
      title={hint}
      aria-label={`${label}を替える`}
      onclick={onchoose}
    >
      <img src={pickThumb(pick)} alt="" />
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
