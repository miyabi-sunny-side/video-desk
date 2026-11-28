<script lang="ts">
  import Modal from "./Modal.svelte";
  import { setUpscaleSelection, shelf } from "./shelf.svelte";

  let { onclose }: { onclose: () => void } = $props();

  const presets = $derived(shelf.info?.upscale_presets ?? []);
  const rough = $derived(shelf.roughUpscale ?? "");
  const cut = $derived(shelf.cutUpscale ?? "");

  function chooseRough(event: Event) {
    const value = (event.currentTarget as HTMLSelectElement).value;
    if (value) {
      setUpscaleSelection({ rough: value });
    }
  }

  function chooseCut(event: Event) {
    const value = (event.currentTarget as HTMLSelectElement).value;
    if (value) {
      setUpscaleSelection({ cut: value });
    }
  }
</script>

<Modal title="清書設定" {onclose}>
  {#if presets.length === 0}
    <p class="note">切り替えられる清書プリセットがまだ設定されていません。</p>
  {:else}
    <div class="fields">
      <label class="field">
        <span class="field-label">ラフ動画（1MP 化）</span>
        <select
          aria-label="ラフ動画（1MP 化）"
          data-autofocus
          value={rough}
          onchange={chooseRough}
        >
          {#each presets as preset (preset.name)}
            <option value={preset.name}>{preset.name}</option>
          {/each}
        </select>
      </label>
      <label class="field">
        <span class="field-label">本動画カット（2 倍化）</span>
        <select
          aria-label="本動画カット（2 倍化）"
          value={cut}
          onchange={chooseCut}
        >
          {#each presets as preset (preset.name)}
            <option value={preset.name}>{preset.name}</option>
          {/each}
        </select>
      </label>
    </div>
    <p class="note">次回以降の清書・2 倍化から使われます。</p>
  {/if}
</Modal>

<style lang="sass">
  .fields
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  .field
    display: flex
    flex-direction: column
    gap: var(--sp-1)

  .field-label
    color: var(--c-on-surface)
    font-size: var(--fs-sm)
    font-weight: 500
    line-height: 1.4

  select
    width: 100%
    min-height: 40px
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    color: var(--c-on-surface)
    font-family: inherit
    font-size: var(--fs-md)
    line-height: 1.4
    cursor: pointer

  .note
    margin: var(--sp-3) 0 0
    color: var(--c-muted)
    font-size: var(--fs-xs)
    line-height: 1.4
</style>
