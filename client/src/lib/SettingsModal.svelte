<script lang="ts">
  import { holders } from "./hold";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";
  import { setUpscaleSelection, shelf, toggleHold } from "./shelf.svelte";
  import { SHORTCUTS, shortcutGroups } from "./shortcuts";

  let { onclose }: { onclose: () => void } = $props();

  const presets = $derived(shelf.info?.upscale_presets ?? []);
  const rough = $derived(shelf.roughUpscale ?? "");
  const cut = $derived(shelf.cutUpscale ?? "");
  const held = $derived(shelf.hold?.held ?? false);
  const holding = $derived(
    shelf.hold ? holders(shelf.hold, Date.now() / 1000) : [],
  );
  const groups = $derived(shortcutGroups(SHORTCUTS));

  let toggling = $state(false);
  let holdError = $state<string | null>(null);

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

  async function onToggleHold() {
    if (toggling) {
      return;
    }
    const resuming = held;
    toggling = true;
    holdError = null;
    try {
      await toggleHold();
    } catch (error) {
      const reason = error instanceof Error ? error.message : String(error);
      holdError = `${resuming ? "再開できませんでした" : "待たせられませんでした"}: ${reason}`;
    } finally {
      toggling = false;
    }
  }
</script>

<Modal title="設定" wide {onclose}>
  <div class="settings-stack">
    {#if presets.length > 0}
      <section class="settings-section" aria-label="清書設定">
        <h3 class="section-title">清書設定</h3>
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
      </section>
    {/if}

    {#if shelf.hold}
      <section class="settings-section" aria-label="待機列制御">
        <h3 class="section-title">待機列</h3>
        <div class="hold-row">
          <div class="hold-info">
            <span class="hold-state" class:paused={held}>
              {held ? "一時停止中" : "稼働中"}
            </span>
            {#if held && holding.length > 0}
              <span class="hold-detail">
                {#each holding as one (one.by)}
                  <span>{one.by}「{one.reason}」{one.until}</span>
                {/each}
              </span>
            {:else if shelf.hold.making > 0}
              <span class="hold-detail">生成中 {shelf.hold.making} 件</span>
            {/if}
          </div>
          <button
            class="btn"
            class:primary={held}
            type="button"
            disabled={toggling}
            data-autofocus={presets.length === 0 ? "" : undefined}
            onclick={onToggleHold}
          >
            <Icon name={held ? "play" : "pause"} />
            <span>{held ? "待機列を再開" : "待機列を一時停止"}</span>
          </button>
        </div>
        {#if holdError}
          <p class="problem" role="alert">{holdError}</p>
        {/if}
      </section>
    {/if}

    <section class="settings-section" aria-label="キーボード操作">
      <h3 class="section-title">キーボード操作</h3>
      <div class="shortcut-groups">
        {#each groups as group (group.id)}
          <div class="shortcut-group">
            <h4>{group.title}</h4>
            <ul class="shortcut-list">
              {#each group.items as item (item.action)}
                <li class="shortcut-row">
                  <span class="desc">{item.description}</span>
                  <span class="keys" aria-label={item.keys.join(" ")}>
                    {#each item.keys as cap, idx (idx)}
                      <kbd>{cap}</kbd>
                    {/each}
                  </span>
                </li>
              {/each}
            </ul>
          </div>
        {/each}
      </div>
    </section>
  </div>
</Modal>

<style lang="sass">
  .settings-stack
    display: flex
    flex-direction: column
    gap: var(--sp-4)

  .settings-section
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    padding: var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface)

  .section-title
    margin: 0
    color: var(--c-on-surface)
    font-size: var(--fs-md)
    font-weight: 600
    line-height: 1.3

  .fields
    display: grid
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr))
    gap: var(--sp-3)

  .field
    display: flex
    flex-direction: column
    gap: var(--sp-1)

  .field-label
    color: var(--c-muted)
    font-size: var(--fs-xs)
    font-weight: 500
    line-height: 1.4

  select
    width: 100%
    min-height: 38px
    padding: var(--sp-1) var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-input)
    color: var(--c-on-surface)
    font-family: inherit
    font-size: var(--fs-sm)
    line-height: 1.4
    cursor: pointer

  .note
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-xs)
    line-height: 1.4

  .hold-row
    display: flex
    flex-wrap: wrap
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)

  .hold-info
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)
    font-size: var(--fs-sm)

  .hold-state
    padding: 2px var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    background: var(--c-surface-raised)
    color: var(--c-accent-ink)
    font-size: var(--fs-xs)
    font-weight: 600

    &.paused
      border-color: var(--c-danger)
      background: var(--c-danger-subtle)
      color: var(--c-danger)

  .hold-detail
    display: flex
    flex-wrap: wrap
    gap: var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-xs)
    font-variant-numeric: tabular-nums

  .problem
    margin: 0
    padding: var(--sp-2)
    border-radius: var(--radius-sm)
    background: var(--c-danger-subtle)
    color: var(--c-danger)
    font-size: var(--fs-sm)

  .shortcut-groups
    display: grid
    grid-template-columns: repeat(auto-fit, minmax(260px, 1fr))
    gap: var(--sp-3)

  .shortcut-group
    display: flex
    flex-direction: column
    gap: var(--sp-2)

    h4
      margin: 0
      padding-bottom: var(--sp-1)
      border-bottom: 1px solid var(--c-border-subtle)
      color: var(--c-muted)
      font-size: var(--fs-xs)
      font-weight: 600
      line-height: 1.4

  .shortcut-list
    display: flex
    flex-direction: column
    gap: 6px
    margin: 0
    padding: 0
    list-style: none

  .shortcut-row
    display: flex
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)
    min-height: 26px

  .desc
    min-width: 0
    color: var(--c-on-surface)
    font-size: var(--fs-xs)
    line-height: 1.4

  .keys
    display: inline-flex
    flex-shrink: 0
    align-items: center
    gap: var(--sp-1)

  kbd
    display: inline-flex
    align-items: center
    justify-content: center
    min-width: 22px
    height: 22px
    padding: 0 6px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    box-shadow: inset 0 -1px 0 var(--c-border)
    color: var(--c-on-surface)
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace
    font-size: 11px
    font-weight: 600
    line-height: 1
</style>
