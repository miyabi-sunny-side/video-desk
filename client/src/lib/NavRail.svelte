<script lang="ts">
  import Icon from "./Icon.svelte";
  import { askPreview, shelf } from "./shelf.svelte";
  import type { ListView } from "./workbench";

  let {
    onselectview,
    oncreate,
    oncatalog,
    onrefmods,
    ontheme,
    onsettings,
  }: {
    onselectview: (view: ListView) => void;
    oncreate: () => void;
    oncatalog?: () => void;
    onrefmods?: () => void;
    ontheme: () => void;
    onsettings: () => void;
  } = $props();

  const previewing = $derived(shelf.preview === shelf.current);
  const view = $derived(shelf.nav.view);
  const counts = $derived(shelf.nav.counts);
  const createActive = $derived(
    !previewing && shelf.nav.stageMode === "create",
  );

  const VIEW_ITEMS: { id: ListView; label: string; icon: string }[] = [
    { id: "storyboard", label: "絵コンテ", icon: "storyboard" },
    { id: "inbox", label: "選別待ち", icon: "inbox" },
    { id: "all", label: "作業場", icon: "film" },
    { id: "archive", label: "保管庫", icon: "archive" },
  ];
</script>

<aside class="rail" aria-label="ナビゲーション">
  <a class="brand" href="/" aria-label="video-desk" title="video-desk">
    <svg
      class="brand-mark"
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 64 64"
      width="36"
      height="36"
      aria-hidden="true"
    >
      <defs>
        <linearGradient id="vd-rail-bg" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0%" stop-color="#1b2126" />
          <stop offset="100%" stop-color="#111518" />
        </linearGradient>
        <linearGradient id="vd-rail-hit" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0%" stop-color="#3bc9ae" />
          <stop offset="100%" stop-color="#229982" />
        </linearGradient>
      </defs>
      <rect
        x="2"
        y="2"
        width="60"
        height="60"
        rx="14"
        fill="url(#vd-rail-bg)"
        stroke="#2e3840"
        stroke-width="2"
      />
      <rect
        x="11"
        y="11"
        width="42"
        height="27"
        rx="5.5"
        fill="url(#vd-rail-hit)"
      />
      <path
        d="M27.4 17.8 C27.4 16.9 28.4 16.4 29.2 16.9 L39.8 23.6 C40.5 24.0 40.5 25.0 39.8 25.4 L29.2 32.1 C28.4 32.6 27.4 32.1 27.4 31.2 Z"
        fill="#0d1d1a"
      />
      <rect
        x="11"
        y="42"
        width="12"
        height="11"
        rx="3"
        fill="#273038"
        stroke="#3c4954"
        stroke-width="1.5"
      />
      <rect
        x="26"
        y="42"
        width="12"
        height="11"
        rx="3"
        fill="#273038"
        stroke="#3c4954"
        stroke-width="1.5"
      />
      <rect
        x="41"
        y="42"
        width="12"
        height="11"
        rx="3"
        fill="#273038"
        stroke="#3c4954"
        stroke-width="1.5"
      />
    </svg>
  </a>

  <div class="rail-group" role="group" aria-label="絞り込み">
    {#each VIEW_ITEMS as item (item.id)}
      {@const active = view === item.id}
      <button
        class="rail-item"
        class:active
        type="button"
        aria-label={item.id === "inbox" && counts.inbox > 0
          ? `${item.label} ${counts.inbox} 件`
          : undefined}
        aria-current={active ? "page" : undefined}
        aria-pressed={active}
        onclick={() => onselectview(item.id)}
      >
        <span class="rail-icon">
          <Icon name={item.icon} />
          {#if item.id === "inbox" && counts.inbox > 0}
            <span class="rail-badge" aria-hidden="true">
              {counts.inbox > 99 ? "99+" : counts.inbox}
            </span>
          {/if}
        </span>
        <span class="rail-label">{item.label}</span>
      </button>
    {/each}
  </div>

  <hr class="rail-sep" />

  <div class="rail-group" role="group" aria-label="ステージ">
    <button
      class="rail-item"
      class:active={createActive}
      type="button"
      aria-current={createActive ? "page" : undefined}
      onclick={oncreate}
    >
      <span class="rail-icon">
        <Icon name="plus-square" />
      </span>
      <span class="rail-label">作成</span>
    </button>
    {#if shelf.nav.canPreview || previewing}
      <button
        class="rail-item"
        class:active={previewing}
        type="button"
        aria-current={previewing ? "page" : undefined}
        onclick={() => askPreview(shelf.current)}
      >
        <span class="rail-icon">
          <Icon name="play-circle" />
        </span>
        <span class="rail-label">通し再生</span>
      </button>
    {/if}
  </div>

  {#if oncatalog || (shelf.refmodsAvailable && onrefmods)}
    <hr class="rail-sep" />
    <div class="rail-group" role="group" aria-label="資産">
      {#if oncatalog}
        <button class="rail-item" type="button" onclick={oncatalog}>
          <span class="rail-icon">
            <Icon name="book" />
          </span>
          <span class="rail-label">カタログ</span>
        </button>
      {/if}
      {#if shelf.refmodsAvailable && onrefmods}
        <button class="rail-item" type="button" onclick={onrefmods}>
          <span class="rail-icon">
            <Icon name="layers" />
          </span>
          <span class="rail-label">RefMod</span>
        </button>
      {/if}
    </div>
  {/if}

  <div class="rail-foot">
    <hr class="rail-sep" />
    <div class="rail-group" role="group" aria-label="環境設定">
      <button class="rail-item" type="button" onclick={ontheme}>
        <span class="rail-icon">
          <Icon name="sun" />
        </span>
        <span class="rail-label">テーマ</span>
      </button>
      <button class="rail-item" type="button" onclick={onsettings}>
        <span class="rail-icon">
          <Icon name="settings" />
        </span>
        <span class="rail-label">設定</span>
      </button>
    </div>
  </div>
</aside>

<style lang="sass">
  .rail
    position: sticky
    top: 0
    z-index: 12
    display: flex
    flex-direction: column
    align-items: center
    flex: 0 0 var(--rail-w)
    width: var(--rail-w)
    height: 100dvh
    padding: 6px 0 var(--sp-2)
    background: var(--c-wash-base)
    border-right: 1px solid var(--c-border)
    overflow-y: auto
    scrollbar-width: none

  .brand
    display: flex
    align-items: center
    justify-content: center
    width: 44px
    height: 44px
    margin-bottom: var(--sp-2)
    border-radius: var(--radius-md)
    text-decoration: none
    flex-shrink: 0

    &:hover
      filter: brightness(1.06)

  .brand-mark
    display: block
    width: 36px
    height: 36px

  .rail-group
    display: flex
    flex-direction: column
    align-items: center
    gap: 2px
    width: 100%
    padding: 0 4px

  .rail-sep
    width: 36px
    height: 1px
    margin: var(--sp-2) 0
    border: none
    background: var(--c-border)
    flex-shrink: 0

  .rail-item
    position: relative
    display: flex
    flex-direction: column
    align-items: center
    justify-content: center
    gap: 3px
    width: 100%
    min-height: 48px
    padding: 6px 2px
    border: none
    border-radius: var(--radius-md)
    background: transparent
    color: var(--c-muted)
    font-family: inherit
    font-size: 10.5px
    font-weight: 500
    line-height: 1.15
    cursor: pointer
    white-space: nowrap

    &:hover
      background: var(--c-hover-1)
      color: var(--c-on-surface)

    &.active
      background: var(--c-accent-subtle)
      color: var(--c-accent-ink)
      font-weight: 600

      &::before
        content: ""
        position: absolute
        left: -4px
        top: 8px
        bottom: 8px
        width: 3px
        border-radius: 0 2px 2px 0
        background: var(--c-accent)

  .rail-icon
    position: relative
    display: inline-flex
    align-items: center
    justify-content: center
    font-size: 16px

  .rail-badge
    position: absolute
    top: -5px
    right: -11px
    min-width: 16px
    height: 16px
    padding: 0 4px
    border-radius: var(--radius-full)
    background: var(--c-accent)
    color: var(--c-on-accent)
    font-size: 10px
    font-weight: 700
    font-variant-numeric: tabular-nums
    line-height: 16px
    text-align: center

  .rail-label
    max-width: 100%
    overflow: hidden
    text-overflow: ellipsis

  .rail-foot
    display: flex
    flex-direction: column
    align-items: center
    width: 100%
    margin-top: auto
    padding-top: var(--sp-2)
</style>
