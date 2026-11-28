<script lang="ts">
  import Modal from "./Modal.svelte";
  import { SHORTCUTS, shortcutGroups, type ShortcutSpec } from "./shortcuts";

  let {
    onclose,
    specs = SHORTCUTS,
  }: {
    onclose: () => void;
    specs?: readonly ShortcutSpec[];
  } = $props();

  const groups = $derived(shortcutGroups(specs));
</script>

<Modal title="キーボード操作" {onclose}>
  <div class="groups">
    {#each groups as group (group.id)}
      <section class="group" aria-label={group.title}>
        <h3>{group.title}</h3>
        <ul class="list">
          {#each group.items as item (item.action)}
            <li class="row">
              <span class="desc">{item.description}</span>
              <span class="keys" aria-label={item.keys.join(" ")}>
                {#each item.keys as cap, idx (idx)}
                  <kbd>{cap}</kbd>
                {/each}
              </span>
            </li>
          {/each}
        </ul>
      </section>
    {/each}
  </div>
</Modal>

<style lang="sass">
  .groups
    display: flex
    flex-direction: column
    gap: var(--sp-4)

  .group
    display: flex
    flex-direction: column
    gap: var(--sp-2)

  h3
    margin: 0
    padding-bottom: var(--sp-1)
    border-bottom: 1px solid var(--c-border)
    color: var(--c-muted)
    font-size: var(--fs-xs)
    font-weight: 600
    line-height: 1.4

  .list
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    margin: 0
    padding: 0
    list-style: none

  .row
    display: flex
    align-items: center
    justify-content: space-between
    gap: var(--sp-3)
    min-height: 28px

  .desc
    min-width: 0
    color: var(--c-on-surface)
    font-size: var(--fs-sm)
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
    min-width: 24px
    height: 24px
    padding: 0 7px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    box-shadow: inset 0 -1px 0 var(--c-border)
    color: var(--c-on-surface)
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace
    font-size: var(--fs-xs)
    font-weight: 600
    line-height: 1
</style>
