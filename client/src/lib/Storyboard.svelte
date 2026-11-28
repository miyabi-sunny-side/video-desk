<script lang="ts">
  import type { Job } from "./api";
  import Icon from "./Icon.svelte";
  import { made as hasMade, takeFile, tally, viewed } from "./takes";
  import { status } from "./view";
  import {
    buildStoryboard,
    isMilestone,
    needsReview,
    takeBadges,
  } from "./workbench";

  let {
    jobs,
    now,
    reordering = false,
    selectedId = null,
    playing = null,
    previewing = false,
    onselect,
    onimport,
    ongacha,
    onbridge,
    onplay,
    onmovekf,
    onreorderkf,
  }: {
    /** Full ordered job list under the current label. */
    jobs: Job[];
    /** Current epoch time in seconds. */
    now: number;
    /** Explicit reorder mode for Storyboard keyframes. */
    reordering?: boolean;
    /** Currently selected job id in the right-hand detail stage. */
    selectedId?: string | null;
    /** Currently playing video id during continuous preview. */
    playing?: string | null;
    /** Whether continuous preview is currently open. */
    previewing?: boolean;
    /** Opens a keyframe or cut in the detail stage. */
    onselect: (job: Job) => void;
    /** Opens image picker to directly import a hand-held/depot image as a keyframe. */
    onimport: () => void;
    /** Starts a fast 0.1MP ラフ動画 from a keyframe (or fresh ラフ動画 when null). */
    ongacha: (fromKeyframe: Job | null) => void;
    /** Starts a 2step 本動画カット bridging `start -> end` in 1 tap. */
    onbridge: (start: Job, end: Job) => void;
    /** Opens continuous Storyboard preview. */
    onplay: () => void;
    /** Moves a keyframe up (-1) or down (+1) in the Storyboard order. */
    onmovekf: (id: string, delta: -1 | 1) => void;
    /** Moves keyframe `fromId` directly onto the slot of `toId` via drag-and-drop. */
    onreorderkf?: (fromId: string, toId: string) => void;
  } = $props();

  let draggingId = $state<string | null>(null);
  let overId = $state<string | null>(null);
  let timelineEl = $state<HTMLOListElement | undefined>();

  function kfAtPointer(clientY: number): string | null {
    if (!timelineEl) {
      return null;
    }
    const cards = Array.from(
      timelineEl.querySelectorAll<HTMLElement>("[data-keyframe]"),
    );
    let best: { id: string; dist: number } | null = null;
    for (const card of cards) {
      const rect = card.getBoundingClientRect();
      const mid = (rect.top + rect.bottom) / 2;
      const dist = Math.abs(clientY - mid);
      const id = card.dataset.keyframe;
      if (id && (best === null || dist < best.dist)) {
        best = { id, dist };
      }
    }
    return best?.id ?? null;
  }

  function startKfDrag(id: string, event: PointerEvent) {
    if (event.button !== 0 || !onreorderkf) {
      return;
    }
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    draggingId = id;
    overId = id;
  }

  function moveKfDrag(event: PointerEvent) {
    if (!draggingId) {
      return;
    }
    const target = kfAtPointer(event.clientY);
    if (target) {
      overId = target;
    }
  }

  function endKfDrag() {
    if (draggingId && overId && draggingId !== overId) {
      onreorderkf?.(draggingId, overId);
    }
    draggingId = null;
    overId = null;
  }

  const board = $derived(buildStoryboard(jobs));
  const empty = $derived(
    board.keyframeCount === 0 && board.standaloneCuts.length === 0,
  );
  const lastEntry = $derived(
    board.entries.length > 0 ? board.entries[board.entries.length - 1] : null,
  );

  function cutMeta(cut: Job): {
    thumb: string | null;
    line: string;
    tone: "muted" | "busy" | "danger" | "done";
    badges: string[];
    confirmed: boolean;
    waiting: boolean;
    countText: string | null;
  } {
    const at = viewed(cut, null);
    const ready = hasMade(at);
    const standing = status(cut, now, null);
    const count = tally(cut);
    return {
      thumb: ready ? takeFile(cut, at.n) : null,
      line:
        standing.text ||
        (isMilestone(cut)
          ? "カット OK"
          : needsReview(cut)
            ? "選別待ち"
            : `${cut.seconds} 秒`),
      tone: standing.tone,
      badges: takeBadges(at),
      confirmed: isMilestone(cut),
      waiting: needsReview(cut),
      countText: count?.text ?? null,
    };
  }
</script>

<section class="storyboard" aria-label="絵コンテ">
  {#if empty}
    <div class="empty-board">
      <p class="empty-title">絵コンテはまだ空です</p>
      <p class="empty-hint">
        最初の KF（基準静止画）を置くか、ラフ動画から始められます。
      </p>
      <div class="empty-actions">
        <button class="btn primary-soft" type="button" onclick={onimport}>
          <Icon name="image-plus" />
          <span>画像から KF を追加</span>
        </button>
        <button class="btn" type="button" onclick={() => ongacha(null)}>
          <Icon name="film" />
          <span>ラフ動画から始める</span>
        </button>
      </div>
    </div>
  {:else}
    <div class="board-head">
      <button class="btn compact" type="button" onclick={onimport}>
        <Icon name="image-plus" />
        <span>KF を追加</span>
      </button>
      {#if board.cutCount > 0 && !previewing}
        <button class="btn compact primary-soft" type="button" onclick={onplay}>
          <Icon name="play" />
          <span>通し再生（{board.cutCount} カット）</span>
        </button>
      {/if}
    </div>

    <ol class="timeline" aria-label="絵コンテの並び" bind:this={timelineEl}>
      {#each board.entries as entry (entry.keyframe.id)}
        {@const kf = entry.keyframe}
        {@const kfAt = viewed(kf, null)}
        {@const kfSrc = hasMade(kfAt) ? takeFile(kf, kfAt.n) : null}
        <li class="slot">
          <div
            class="kf-card"
            class:selected={selectedId === kf.id}
            class:dragging={draggingId === kf.id}
            class:drop-target={draggingId !== null &&
              draggingId !== kf.id &&
              overId === kf.id}
            data-keyframe={kf.id}
          >
            {#if reordering && board.entries.length > 1}
              {#if onreorderkf}
                <button
                  class="icon-btn mini kf-grip"
                  type="button"
                  aria-label={`KF ${entry.index} をドラッグして移動`}
                  title="ドラッグで先頭や途中へ一気に移動"
                  onpointerdown={(event) => startKfDrag(kf.id, event)}
                  onpointermove={moveKfDrag}
                  onpointerup={endKfDrag}
                  onpointercancel={endKfDrag}
                  onlostpointercapture={endKfDrag}
                >
                  <Icon name="grip-vertical" />
                </button>
              {/if}
              <div class="kf-order">
                <button
                  class="icon-btn mini"
                  type="button"
                  aria-label={`KF ${entry.index} を上へ`}
                  disabled={entry.index === 1}
                  onclick={() => onmovekf(kf.id, -1)}
                >
                  <Icon name="chevron-up" />
                </button>
                <button
                  class="icon-btn mini"
                  type="button"
                  aria-label={`KF ${entry.index} を下へ`}
                  disabled={entry.index === board.entries.length}
                  onclick={() => onmovekf(kf.id, 1)}
                >
                  <Icon name="chevron-down" />
                </button>
              </div>
            {/if}

            <button
              class="kf-main"
              type="button"
              aria-current={selectedId === kf.id ? "true" : undefined}
              onclick={() => onselect(kf)}
            >
              <span class="kf-badge">KF {entry.index}</span>
              {#if kfSrc}
                <img class="kf-thumb" src={kfSrc} alt="" loading="lazy" />
              {/if}
              <span class="kf-text">
                <span class="kf-title">{kf.instruction || "キーフレーム"}</span>
                <span class="kf-sub">キーフレーム静止画</span>
              </span>
            </button>

            <button
              class="btn quiet kf-gacha"
              type="button"
              title={`KF ${entry.index} を開始画にしてラフ動画を撮る`}
              onclick={() => ongacha(kf)}
            >
              <Icon name="sparkles" />
              <span>ラフ動画</span>
            </button>
          </div>

          {#if entry.nextKeyframe}
            {@const nextKf = entry.nextKeyframe}
            <div class="bridge">
              <span class="stem" aria-hidden="true"></span>
              {#if entry.cut}
                {@const cut = entry.cut}
                {@const info = cutMeta(cut)}
                <div
                  class="cut-card"
                  class:selected={selectedId === cut.id}
                  class:playing={playing === cut.id}
                  class:confirmed={info.confirmed}
                  data-cut={cut.id}
                >
                  <button
                    class="cut-main"
                    type="button"
                    aria-current={selectedId === cut.id ? "true" : undefined}
                    onclick={() => onselect(cut)}
                  >
                    {#if info.thumb}
                      <!-- svelte-ignore a11y_media_has_caption -->
                      <video
                        class="cut-thumb"
                        src={info.thumb}
                        muted
                        playsinline
                        preload="metadata"
                      ></video>
                    {:else}
                      <span class="cut-icon"><Icon name="film" /></span>
                    {/if}
                    <span class="cut-text">
                      <span class="cut-head">
                        <span class="cut-tag">
                          カット {entry.index}→{entry.index + 1}
                        </span>
                        {#if info.confirmed}
                          <span class="cut-star" title="カット OK">
                            <Icon name="star-filled" />
                          </span>
                        {:else if info.waiting}
                          <span class="review-dot" title="選別待ち"></span>
                        {/if}
                        {#each info.badges as badge (badge)}
                          <span class="cut-badge">{badge}</span>
                        {/each}
                        {#if info.countText}
                          <span class="cut-count">{info.countText}</span>
                        {/if}
                      </span>
                      <span
                        class="cut-line"
                        class:busy={info.tone === "busy"}
                        class:danger={info.tone === "danger"}
                      >
                        {cut.instruction || info.line}
                      </span>
                    </span>
                    <span class="cut-arrow" aria-hidden="true">
                      <Icon name="chevron-right" />
                    </span>
                  </button>
                  <button
                    class="icon-btn mini cut-new"
                    type="button"
                    aria-label={`KF ${entry.index}→${entry.index + 1} の別カットを撮る`}
                    title={`KF ${entry.index}→${entry.index + 1} の別案カットを撮る`}
                    onclick={() => onbridge(kf, nextKf)}
                  >
                    <Icon name="plus" />
                  </button>
                </div>
              {:else}
                <button
                  class="bridge-btn"
                  type="button"
                  onclick={() => onbridge(kf, nextKf)}
                >
                  <Icon name="plus" />
                  <span
                    >KF {entry.index} → KF {entry.index + 1} の本動画カットを撮る</span
                  >
                </button>
              {/if}
              <span class="stem" aria-hidden="true"></span>
            </div>
          {/if}
        </li>
      {/each}
    </ol>

    {#if lastEntry}
      <div class="board-foot">
        <button
          class="btn quiet foot-btn"
          type="button"
          onclick={() => ongacha(lastEntry.keyframe)}
        >
          <Icon name="sparkles" />
          <span>KF {lastEntry.index} から次のラフ動画を撮る</span>
        </button>
      </div>
    {/if}

    {#if board.standaloneCuts.length > 0}
      <div class="standalone">
        <p class="standalone-label">本編カット（単体）</p>
        <ul class="standalone-list">
          {#each board.standaloneCuts as cut (cut.id)}
            {@const info = cutMeta(cut)}
            <li>
              <div
                class="cut-card confirmed"
                class:selected={selectedId === cut.id}
                class:playing={playing === cut.id}
              >
                <button
                  class="cut-main"
                  type="button"
                  aria-current={selectedId === cut.id ? "true" : undefined}
                  onclick={() => onselect(cut)}
                >
                  {#if info.thumb}
                    <!-- svelte-ignore a11y_media_has_caption -->
                    <video
                      class="cut-thumb"
                      src={info.thumb}
                      muted
                      playsinline
                      preload="metadata"
                    ></video>
                  {:else}
                    <span class="cut-icon"><Icon name="film" /></span>
                  {/if}
                  <span class="cut-text">
                    <span class="cut-head">
                      <span class="cut-star"><Icon name="star-filled" /></span>
                      {#each info.badges as badge (badge)}
                        <span class="cut-badge">{badge}</span>
                      {/each}
                    </span>
                    <span class="cut-line">{cut.instruction || info.line}</span>
                  </span>
                  <span class="cut-arrow" aria-hidden="true">
                    <Icon name="chevron-right" />
                  </span>
                </button>
              </div>
            </li>
          {/each}
        </ul>
      </div>
    {/if}
  {/if}
</section>

<style lang="sass">
  .storyboard
    display: flex
    flex-direction: column
    gap: var(--sp-3)

  .empty-board
    display: flex
    flex-direction: column
    align-items: center
    gap: var(--sp-2)
    padding: var(--sp-5) var(--sp-4)
    border: 1px dashed var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface-raised)
    text-align: center

  .empty-title
    margin: 0
    font-size: var(--fs-md)
    font-weight: 600

  .empty-hint
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .empty-actions
    display: flex
    flex-wrap: wrap
    justify-content: center
    gap: var(--sp-2)
    margin-top: var(--sp-2)

    .btn
      display: inline-flex
      align-items: center
      gap: var(--sp-1)

  .primary-soft
    border-color: var(--c-accent)
    background: var(--c-accent-subtle)
    color: var(--c-accent)

  .board-head
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)

  .compact
    display: inline-flex
    align-items: center
    gap: var(--sp-1)
    min-height: 34px
    padding: var(--sp-1) var(--sp-3)
    font-size: var(--fs-xs)

  .timeline
    display: flex
    flex-direction: column
    margin: 0
    padding: 0
    list-style: none

  .slot
    display: flex
    flex-direction: column

  .kf-card
    display: flex
    align-items: center
    gap: var(--sp-2)
    padding: var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface-raised)

    &.selected
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)

    &.dragging
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)
      opacity: 0.75

    &.drop-target
      box-shadow: 0 -2px 0 0 var(--c-accent)

  .kf-grip
    flex-shrink: 0
    color: var(--c-muted)
    cursor: grab
    touch-action: none
    user-select: none

    &:active
      cursor: grabbing

  .kf-order
    display: flex
    flex-direction: column
    flex-shrink: 0

  .mini
    width: 28px
    height: 28px

  .kf-main
    display: flex
    flex: 1
    align-items: center
    gap: var(--sp-2)
    min-width: 0
    padding: 0
    border: none
    background: transparent
    color: inherit
    text-align: left
    cursor: pointer

  .kf-badge
    flex-shrink: 0
    padding: 2px 7px
    border-radius: var(--radius-sm)
    background: var(--c-accent-subtle)
    color: var(--c-accent)
    font-size: var(--fs-xs)
    font-weight: 700
    font-variant-numeric: tabular-nums

  .kf-thumb
    flex-shrink: 0
    width: 72px
    height: 44px
    border-radius: var(--radius-sm)
    background: #000
    object-fit: cover

  .kf-text
    display: flex
    flex: 1
    flex-direction: column
    min-width: 0

  .kf-title
    overflow: hidden
    font-size: var(--fs-sm)
    font-weight: 500
    text-overflow: ellipsis
    white-space: nowrap

  .kf-sub
    overflow: hidden
    color: var(--c-muted)
    font-size: var(--fs-xs)
    text-overflow: ellipsis
    white-space: nowrap

  @media (max-width: 440px)
    .kf-card
      gap: var(--sp-1)
      padding: var(--sp-1) var(--sp-2)

    .kf-main
      gap: var(--sp-1)

    .kf-thumb
      width: 48px
      height: 32px

    .kf-sub
      display: none

    .cut-thumb
      width: 48px
      height: 30px

  .kf-gacha
    display: inline-flex
    flex-shrink: 0
    align-items: center
    gap: var(--sp-1)
    padding: var(--sp-1) var(--sp-2)
    font-size: var(--fs-xs)
    white-space: nowrap

  .bridge
    display: flex
    flex-direction: column
    align-items: stretch
    padding-left: var(--sp-4)

  .stem
    width: 2px
    height: 10px
    margin-left: 16px
    background: var(--c-border)

  .bridge-btn
    display: inline-flex
    align-items: center
    justify-content: center
    gap: var(--sp-1)
    min-height: 38px
    padding: var(--sp-1) var(--sp-3)
    border: 1px dashed var(--c-accent)
    border-radius: var(--radius-md)
    background: var(--c-accent-subtle)
    color: var(--c-accent)
    font-size: var(--fs-sm)
    font-weight: 500
    cursor: pointer

    &:hover
      background: var(--c-hover-2)

  .cut-card
    display: flex
    align-items: center
    gap: var(--sp-1)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface)

    &.confirmed
      border-color: var(--c-accent)

    &.selected
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)

    &.playing
      border-color: var(--c-accent)

  .cut-main
    display: flex
    flex: 1
    align-items: center
    gap: var(--sp-2)
    min-width: 0
    padding: var(--sp-2)
    border: none
    background: transparent
    color: inherit
    text-align: left
    cursor: pointer

  .cut-thumb
    flex-shrink: 0
    width: 64px
    height: 38px
    border-radius: var(--radius-sm)
    background: #000
    object-fit: cover

  .cut-icon
    display: flex
    flex-shrink: 0
    align-items: center
    justify-content: center
    width: 36px
    height: 36px
    color: var(--c-muted)

  .cut-text
    display: flex
    flex: 1
    flex-direction: column
    gap: 2px
    min-width: 0

  .cut-head
    display: flex
    align-items: center
    gap: var(--sp-1)
    font-size: var(--fs-xs)

  .cut-tag
    color: var(--c-muted)
    font-weight: 600

  .cut-star
    display: inline-flex
    color: var(--c-accent)

  .review-dot
    width: 7px
    height: 7px
    border-radius: var(--radius-full)
    background: var(--c-accent)

  .cut-badge, .cut-count
    padding: 0 5px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    color: var(--c-muted)
    font-size: 11px
    font-variant-numeric: tabular-nums

  .cut-line
    overflow: hidden
    font-size: var(--fs-sm)
    text-overflow: ellipsis
    white-space: nowrap

    &.busy
      color: var(--c-accent)

    &.danger
      color: var(--c-danger)

  .cut-arrow
    flex-shrink: 0
    color: var(--c-muted)

  .cut-new
    flex-shrink: 0
    margin-right: var(--sp-1)
    color: var(--c-muted)

  .board-foot
    display: flex
    padding-top: var(--sp-1)

  .foot-btn
    display: inline-flex
    align-items: center
    gap: var(--sp-1)
    width: 100%
    justify-content: center
    font-size: var(--fs-sm)

  .standalone
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    padding-top: var(--sp-2)
    border-top: 1px solid var(--c-border)

  .standalone-label
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-xs)
    font-weight: 600

  .standalone-list
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    margin: 0
    padding: 0
    list-style: none
</style>
