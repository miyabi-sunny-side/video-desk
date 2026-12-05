<script lang="ts">
  import Modal from "./Modal.svelte";

  let {
    steps,
    preset = null,
    onrun,
    onclose,
  }: {
    /** Model's full default sampling steps (e.g. 8). */
    steps: number;
    /** Active upscaling preset name for cuts, shown on the 2x option when configured. */
    preset?: string | null;
    onrun: (choice: { steps: boolean; upscale: boolean }) => void;
    onclose: () => void;
  } = $props();

  let doSteps = $state(true);
  let doUpscale = $state(true);
  const runnable = $derived(doSteps || doUpscale);

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (!runnable) {
      return;
    }
    onrun({ steps: doSteps, upscale: doUpscale });
  }
</script>

<Modal title="清書" {onclose}>
  <form class="refine-form" onsubmit={submit}>
    <div class="options">
      <label class="option" class:selected={doSteps}>
        <input type="checkbox" bind:checked={doSteps} />
        <span class="option-body">
          <span class="option-title">標準ステップ清書（{steps}step）</span>
          <span class="option-note">
            同 seed・モデル・解像度で {steps}step に作り直す
          </span>
        </span>
      </label>
      <label class="option" class:selected={doUpscale}>
        <input type="checkbox" bind:checked={doUpscale} />
        <span class="option-body">
          <span class="option-title">解像度 2 倍化</span>
          <span class="option-note">
            {#if preset}
              {doSteps
                ? `清書した動画を「${preset}」で 2 倍にする`
                : `今のテイクを「${preset}」で 2 倍にする`}
            {:else}
              {doSteps
                ? "清書した動画を続けて SeedVR2 で 2 倍にする"
                : "今のテイクを SeedVR2 で 2 倍にする"}
            {/if}
          </span>
        </span>
      </label>
    </div>
    <div class="actions">
      <button class="btn" type="button" onclick={onclose}>やめる</button>
      <button
        class="btn primary"
        type="submit"
        data-autofocus
        disabled={!runnable}
      >
        実行
      </button>
    </div>
  </form>
</Modal>

<style lang="sass">
  .refine-form
    display: flex
    flex-direction: column

  .options
    display: flex
    flex-direction: column
    gap: var(--sp-2)

  .option
    display: flex
    align-items: flex-start
    gap: var(--sp-3)
    min-height: 44px
    padding: var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    cursor: pointer

    &:hover
      background: var(--c-hover-1)

    &.selected
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)

    input
      flex-shrink: 0
      width: 16px
      height: 16px
      margin: 2px 0 0
      accent-color: var(--c-accent)
      cursor: pointer

  .option-body
    display: flex
    flex-direction: column
    gap: 2px
    min-width: 0

  .option-title
    font-size: var(--fs-md)
    font-weight: 500
    line-height: 1.3
    font-variant-numeric: tabular-nums

  .option-note
    color: var(--c-muted)
    font-size: var(--fs-xs)
    line-height: 1.4

  .actions
    display: flex
    justify-content: flex-end
    gap: var(--sp-2)
    margin-top: var(--sp-4)
</style>
