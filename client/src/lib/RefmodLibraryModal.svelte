<script lang="ts">
  import {
    Refused,
    cloneRefmod,
    type RefmodChangeResult,
    type RefmodItem,
  } from "./api";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";
  import { formatRefmodUpdated, suggestRefmodCopyName } from "./refmod";

  let {
    items,
    allNames,
    oncreate,
    onedit,
    ondelete,
    onapplied,
    onclose,
  }: {
    items: RefmodItem[];
    allNames: readonly string[];
    oncreate: () => void;
    onedit: (name: string) => void;
    ondelete: (name: string) => void;
    onapplied: (result: RefmodChangeResult) => void;
    onclose: () => void;
  } = $props();

  let cloning = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let error = $state<string | null>(null);

  async function handleQuickClone(item: RefmodItem) {
    if (cloning || !item.can_manage) {
      return;
    }
    const target = suggestRefmodCopyName(item.name, allNames);
    cloning = item.name;
    error = null;
    notice = null;
    try {
      const res = await cloneRefmod(item.name, target);
      onapplied(res);
      notice = `「${item.name}」を「${res.name}」へ複製しました`;
    } catch (err) {
      error =
        err instanceof Refused ? err.message : "RefMod を複製できませんでした";
    } finally {
      cloning = null;
    }
  }
</script>

<Modal title="RefMod 管理" wide {onclose}>
  <div class="library-wrap">
    <div class="library-bar">
      <span class="library-count">{items.length} 件の RefMod</span>
      <button
        class="btn primary small"
        type="button"
        disabled={cloning !== null}
        onclick={oncreate}
      >
        <Icon name="plus" />
        <span>新規作成</span>
      </button>
    </div>

    {#if notice}
      <p class="library-notice" role="status">{notice}</p>
    {/if}
    {#if error}
      <p class="problem" role="alert">{error}</p>
    {/if}

    {#if items.length > 0}
      <ul class="library-list">
        {#each items as item (item.name)}
          {@const updated = formatRefmodUpdated(item.updated_unix)}
          <li class="library-row">
            <div class="row-thumb">
              {#if item.assets.length > 0}
                <img
                  src={item.assets[0].thumb}
                  alt={item.name}
                  loading="lazy"
                />
              {:else}
                <Icon name="layers" />
              {/if}
            </div>
            <div class="row-main">
              <div class="row-head">
                <span class="row-name">{item.name}</span>
                {#if item.members > 0}
                  <span class="badge">{item.members} 枚</span>
                {/if}
                {#if item.tokens > 0}
                  <span class="badge">{item.tokens.toLocaleString()} tok</span>
                {/if}
                {#if item.resolution > 0}
                  <span class="badge">{item.resolution}px</span>
                {/if}
                {#if updated}
                  <span class="badge">{updated}</span>
                {/if}
                {#if !item.can_manage}
                  <span class="badge">組込み</span>
                {/if}
              </div>
              <p class="row-desc" class:empty={!item.description}>
                {item.description || "外見要約未設定"}
              </p>
            </div>
            <div class="row-actions">
              <button
                class="btn small"
                type="button"
                disabled={cloning !== null}
                onclick={() => onedit(item.name)}
              >
                <Icon name="pencil" />
                <span>編集</span>
              </button>
              <button
                class="btn small"
                type="button"
                disabled={cloning !== null || !item.can_manage}
                title={item.can_manage
                  ? "再ベイクなしで別名バックアップを即作成"
                  : "組込みサンプルは直接複製できません（編集から VAE 復元 → 別名コピー）"}
                onclick={() => void handleQuickClone(item)}
              >
                <Icon name="layers" />
                <span>{cloning === item.name ? "複製中…" : "複製"}</span>
              </button>
              <button
                class="icon-btn danger"
                type="button"
                aria-label={`${item.name} を削除`}
                title="削除"
                disabled={cloning !== null}
                onclick={() => ondelete(item.name)}
              >
                <Icon name="trash" />
              </button>
            </div>
          </li>
        {/each}
      </ul>
    {:else}
      <div class="library-empty">
        <p>まだ RefMod がありません。右上の「新規作成」から始められます。</p>
      </div>
    {/if}
  </div>
</Modal>

<style lang="sass">
  .library-wrap
    display: flex
    flex-direction: column
    gap: var(--sp-2)

  .library-bar
    display: flex
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)

  .library-count
    font-size: var(--fs-sm)
    color: var(--c-muted)
    font-variant-numeric: tabular-nums

  .btn.small
    display: inline-flex
    align-items: center
    gap: 4px
    padding: 4px 10px
    font-size: var(--fs-xs)

  .btn.primary
    border-color: var(--c-accent)
    background: var(--c-accent)
    color: var(--c-on-accent)
    font-weight: 600

    &:hover:not(:disabled)
      background: var(--c-accent)
      filter: brightness(1.08)

  .library-list
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    margin: 0
    padding: 0
    list-style: none
    max-height: 55dvh
    overflow-y: auto

  .library-row
    display: flex
    align-items: center
    gap: var(--sp-3)
    padding: var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface)

  .row-thumb
    flex-shrink: 0
    width: 48px
    height: 48px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-muted)
    display: flex
    align-items: center
    justify-content: center
    overflow: hidden

    img
      width: 100%
      height: 100%
      object-fit: cover

  .row-main
    flex: 1 1 0
    min-width: 0
    display: flex
    flex-direction: column
    gap: 2px

  .row-head
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-1)
    font-variant-numeric: tabular-nums

  .row-name
    font-size: var(--fs-sm)
    font-weight: 600
    color: var(--c-on-surface)
    margin-right: var(--sp-1)

  .badge
    padding: 1px 6px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    background: var(--c-surface-raised)
    color: var(--c-muted)
    font-size: var(--fs-xs)

  .row-desc
    margin: 0
    font-size: var(--fs-xs)
    color: var(--c-muted)
    overflow: hidden
    text-overflow: ellipsis
    white-space: nowrap

    &.empty
      font-style: italic

  .row-actions
    flex-shrink: 0
    display: flex
    align-items: center
    gap: var(--sp-1)

  .library-empty
    padding: var(--sp-4)
    border: 1px dashed var(--c-border)
    border-radius: var(--radius-md)
    text-align: center

    p
      margin: 0
      color: var(--c-muted)
      font-size: var(--fs-sm)

  .library-notice
    margin: 0
    padding: var(--sp-2)
    border: 1px solid var(--c-accent)
    border-radius: var(--radius-sm)
    background: var(--c-accent-subtle)
    color: var(--c-on-surface)
    font-size: var(--fs-sm)

  .problem
    margin: 0
    padding: var(--sp-2)
    border-radius: var(--radius-sm)
    background: var(--c-danger-subtle)
    color: var(--c-danger)
    font-size: var(--fs-sm)
</style>
