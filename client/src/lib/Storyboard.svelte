<script lang="ts">
  import type { Info, Job } from "./api";
  import Icon from "./Icon.svelte";
  import Menu, { type MenuEntry } from "./Menu.svelte";
  import { menuOpener } from "./press";
  import RefineModal from "./RefineModal.svelte";
  import { shelf } from "./shelf.svelte";
  import {
    cutMenuEntries,
    kfMenuEntries,
    type CutMenuAction,
    type KfMenuAction,
  } from "./storyboardMenu";
  import { made as hasMade, takeFile, tally, viewed } from "./takes";
  import { status, stillName } from "./view";
  import {
    buildStoryboard,
    isMilestone,
    needsReview,
    rowActivity,
    takeBadges,
    type RowActivity,
    type StoryboardEntry,
  } from "./workbench";

  let {
    jobs,
    info = null,
    videos = [],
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
    onplayfrom,
    onmovekf,
    onreorderkf,
    onrefineStill,
    onrefine,
    onupscale,
    oncopystyle,
    onedit,
    onmilestone,
    onarchive,
    onmove,
    ondelete,
  }: {
    /** Full ordered job list under the current label. */
    jobs: Job[];
    /** Desk capabilities (upscale, image models) for context-menu eligibility. */
    info?: Info | null;
    /** Ordered video IDs included in continuous playback. */
    videos?: string[];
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
    /** Opens image picker to directly import a local or library image as a keyframe. */
    onimport: () => void;
    /** Starts a 0.4MP 2step ラフ動画 from a keyframe (or fresh ラフ動画 when null). */
    ongacha: (fromKeyframe: Job | null) => void;
    /** Starts a 2step 本動画カット bridging `start -> end` in 1 tap. */
    onbridge: (start: Job, end: Job) => void;
    /** Opens continuous Storyboard preview. */
    onplay: () => void;
    /** Opens (or jumps) continuous preview starting at `cutId`. */
    onplayfrom?: (cutId: string) => void;
    /** Moves a keyframe up (-1) or down (+1) in the Storyboard order. */
    onmovekf: (id: string, delta: -1 | 1) => void;
    /** Moves keyframe `fromId` directly onto the slot of `toId` via drag-and-drop. */
    onreorderkf?: (fromId: string, toId: string) => void;
    /** Sends a keyframe still into もう 1 段補正 (still repair). */
    onrefineStill?: (kf: Job, takeN: number) => void;
    /** Refines a draft video cut take (optionally chained with 2x upscale). */
    onrefine?: (cut: Job, takeN: number, opts?: { upscale?: boolean }) => void;
    /** 2x upscales a finished full-step video cut take. */
    onupscale?: (cut: Job, takeN: number) => void;
    /** Copies prompt and reference pictures from `job`. */
    oncopystyle?: (job: Job) => void;
    /** Reloads full job parameters into the creation workbench for retaking. */
    onedit?: (job: Job) => void;
    /** Pins or unpins a keyframe/cut milestone. */
    onmilestone?: (job: Job, next: boolean) => void;
    /** Sends an unconfirmed cut into the archive. */
    onarchive?: (job: Job, archived: boolean) => void;
    /** Opens the move-label dialog for `job`. */
    onmove?: (job: Job) => void;
    /** Opens delete confirmation for `job`. */
    ondelete?: (job: Job) => void;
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
    activity: RowActivity;
    badges: string[];
    confirmed: boolean;
    waiting: boolean;
    countText: string | null;
  } {
    const at = viewed(cut, null);
    const ready = hasMade(at);
    const standing = status(cut, now, null);
    const count = tally(cut);
    const activity = rowActivity(cut);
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
      activity,
      badges: takeBadges(at),
      confirmed: isMilestone(cut),
      waiting: needsReview(cut),
      countText: count?.text ?? null,
    };
  }

  type ContextMenuState =
    | {
        kind: "kf";
        kfId: string;
        x: number;
        y: number;
        anchor: HTMLElement;
      }
    | {
        kind: "cut";
        cutId: string;
        startKfId: string | null;
        endKfId: string | null;
        x: number;
        y: number;
        anchor: HTMLElement;
      };

  let contextMenu = $state<ContextMenuState | null>(null);
  let refiningCut = $state<{ cut: Job; takeN: number; steps: number } | null>(
    null,
  );

  function openKfMenu(
    kfId: string,
    anchor: HTMLElement,
    at?: { x: number; y: number },
  ) {
    const rect = anchor.getBoundingClientRect();
    contextMenu = {
      kind: "kf",
      kfId,
      x: at ? at.x : rect.left + 12,
      y: at ? at.y : rect.bottom,
      anchor,
    };
  }

  function openCutMenu(
    cutId: string,
    startKfId: string | null,
    endKfId: string | null,
    anchor: HTMLElement,
    at?: { x: number; y: number },
  ) {
    const rect = anchor.getBoundingClientRect();
    contextMenu = {
      kind: "cut",
      cutId,
      startKfId,
      endKfId,
      x: at ? at.x : rect.left + 12,
      y: at ? at.y : rect.bottom,
      anchor,
    };
  }

  function closeContextMenu() {
    const back = contextMenu?.anchor;
    contextMenu = null;
    if (back?.isConnected) {
      back.focus();
    }
  }

  function saveKfPng(kf: Job) {
    const at = viewed(kf, null);
    if (!hasMade(at)) {
      return;
    }
    const link = document.createElement("a");
    link.href = takeFile(kf, at.n);
    link.download = stillName(kf.id, at.n);
    document.body.append(link);
    link.click();
    link.remove();
  }

  function runKfAction(entry: StoryboardEntry, action: KfMenuAction) {
    const kf = entry.keyframe;
    const at = viewed(kf, null);
    switch (action) {
      case "gacha":
        ongacha(kf);
        break;
      case "refine-still":
        onrefineStill?.(kf, at.n);
        break;
      case "bridge":
        if (entry.nextKeyframe) {
          onbridge(kf, entry.nextKeyframe);
        }
        break;
      case "copy-style":
        oncopystyle?.(kf);
        break;
      case "save":
        saveKfPng(kf);
        break;
      case "move-up":
        onmovekf(kf.id, -1);
        break;
      case "move-down":
        onmovekf(kf.id, 1);
        break;
      case "unpin":
        onmilestone?.(kf, false);
        break;
      case "move-label":
        onmove?.(kf);
        break;
      case "delete":
        ondelete?.(kf);
        break;
    }
  }

  function runCutAction(
    cut: Job,
    startKf: Job | null,
    endKf: Job | null,
    action: CutMenuAction,
  ) {
    const at = viewed(cut, null);
    switch (action) {
      case "play-from":
        onplayfrom?.(cut.id);
        break;
      case "refine":
        if (info?.upscale) {
          refiningCut = {
            cut,
            takeN: at.n,
            steps: at.model?.steps ?? 8,
          };
        } else {
          onrefine?.(cut, at.n);
        }
        break;
      case "upscale":
        onupscale?.(cut, at.n);
        break;
      case "retake":
        onedit?.(cut);
        break;
      case "alt-cut":
        if (startKf && endKf) {
          onbridge(startKf, endKf);
        }
        break;
      case "copy-style":
        oncopystyle?.(cut);
        break;
      case "toggle-milestone":
        onmilestone?.(cut, !isMilestone(cut));
        break;
      case "archive":
        onarchive?.(cut, true);
        break;
      case "move-label":
        onmove?.(cut);
        break;
      case "delete":
        ondelete?.(cut);
        break;
    }
  }

  const menuLabel = $derived(
    contextMenu?.kind === "kf" ? "キーフレームの操作" : "本動画カットの操作",
  );

  const menuItems = $derived.by((): MenuEntry[] => {
    const state = contextMenu;
    if (!state) {
      return [];
    }
    if (state.kind === "kf") {
      const entry = board.entries.find((e) => e.keyframe.id === state.kfId);
      if (!entry) {
        return [];
      }
      return kfMenuEntries({
        kf: entry.keyframe,
        index: entry.index,
        total: board.entries.length,
        nextKf: entry.nextKeyframe,
        stillsOffered:
          (info?.image_models.length ?? 0) > 0 && Boolean(onrefineStill),
      }).map((item) =>
        "separator" in item
          ? item
          : {
              text: item.text,
              disabled: item.disabled,
              note: item.note,
              danger: item.danger,
              onselect: () => runKfAction(entry, item.action),
            },
      );
    }
    const cut = jobs.find((j) => j.id === state.cutId);
    if (!cut) {
      return [];
    }
    const startKf = state.startKfId
      ? (jobs.find((j) => j.id === state.startKfId) ?? null)
      : null;
    const endKf = state.endKfId
      ? (jobs.find((j) => j.id === state.endKfId) ?? null)
      : null;
    return cutMenuEntries({
      cut,
      hasBridgePair: Boolean(startKf && endKf),
      playable: Boolean(onplayfrom) && videos.includes(cut.id),
      info,
    }).map((item) =>
      "separator" in item
        ? item
        : {
            text: item.text,
            disabled: item.disabled,
            note: item.note,
            danger: item.danger,
            onselect: () => runCutAction(cut, startKf, endKf, item.action),
          },
    );
  });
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
              title="右クリックでメニュー"
              aria-current={selectedId === kf.id ? "true" : undefined}
              onclick={() => onselect(kf)}
              use:menuOpener={(node, at) => openKfMenu(kf.id, node, at)}
            >
              {#if kfSrc}
                <img class="kf-thumb" src={kfSrc} alt="" loading="lazy" />
              {/if}
              <span class="kf-text">
                <span class="kf-title-row">
                  <span class="kf-badge">KF {entry.index}</span>
                  <span class="kf-title"
                    >{kf.instruction || "キーフレーム"}</span
                  >
                </span>
                <span class="kf-sub">キーフレーム静止画</span>
              </span>
            </button>

            <button
              class="btn quiet kf-gacha"
              type="button"
              aria-label={`KF ${entry.index} からラフ動画`}
              title={`KF ${entry.index} を開始画にしてラフ動画を撮る`}
              onclick={() => ongacha(kf)}
            >
              <Icon name="sparkles" />
              <span>ラフ</span>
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
                    title="右クリックでメニュー"
                    aria-current={selectedId === cut.id ? "true" : undefined}
                    onclick={() => onselect(cut)}
                    use:menuOpener={(node, at) =>
                      openCutMenu(cut.id, kf.id, nextKf.id, node, at)}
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
                        {#if info.activity === "rendering"}
                          <span
                            class="spinner cut-spinner"
                            title="レンダリング中"
                            aria-hidden="true"
                          ></span>
                        {:else if info.activity === "queued"}
                          <span
                            class="cut-clock"
                            title="順番待ち"
                            aria-hidden="true"
                          >
                            <Icon name="clock" />
                          </span>
                        {:else if info.confirmed}
                          <span class="cut-ok-chip" title="カット OK">
                            <Icon name="star-filled" />
                            <span>カット OK</span>
                          </span>
                        {:else if info.activity === "done"}
                          <span
                            class="review-dot"
                            title={info.waiting ? "選別待ち" : "完了"}
                          ></span>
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
                        class:busy={info.activity === "rendering"}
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
        <button class="foot-btn" type="button" onclick={onimport}>
          <Icon name="image-plus" />
          <span>次の KF を画像・素材ライブラリから追加</span>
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
                  title="右クリックでメニュー"
                  aria-current={selectedId === cut.id ? "true" : undefined}
                  onclick={() => onselect(cut)}
                  use:menuOpener={(node, at) =>
                    openCutMenu(cut.id, null, null, node, at)}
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
                      {#if info.activity === "rendering"}
                        <span
                          class="spinner cut-spinner"
                          title="レンダリング中"
                          aria-hidden="true"
                        ></span>
                      {:else if info.activity === "queued"}
                        <span
                          class="cut-clock"
                          title="順番待ち"
                          aria-hidden="true"
                        >
                          <Icon name="clock" />
                        </span>
                      {:else}
                        <span class="cut-star"><Icon name="star-filled" /></span
                        >
                      {/if}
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

{#if contextMenu}
  <Menu
    label={menuLabel}
    items={menuItems}
    x={contextMenu.x}
    y={contextMenu.y}
    onclose={closeContextMenu}
  />
{/if}

{#if refiningCut}
  {@const target = refiningCut}
  <RefineModal
    steps={target.steps}
    preset={shelf.cutUpscale}
    onrun={(choice) => {
      const { cut, takeN } = target;
      refiningCut = null;
      if (choice.steps) {
        onrefine?.(cut, takeN, choice.upscale ? { upscale: true } : undefined);
      } else if (choice.upscale) {
        onupscale?.(cut, takeN);
      }
    }}
    onclose={() => (refiningCut = null)}
  />
{/if}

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
    color: var(--c-accent-ink)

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
    padding: 8px 10px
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
    gap: 10px
    min-width: 0
    padding: 0
    border: none
    background: transparent
    color: inherit
    text-align: left
    cursor: pointer

  .kf-title-row
    display: flex
    align-items: center
    gap: 6px
    min-width: 0

  .kf-badge
    flex-shrink: 0
    padding: 1px 6px
    border-radius: 4px
    background: var(--c-accent-subtle)
    color: var(--c-accent-ink)
    font-size: 11px
    font-weight: 700
    font-variant-numeric: tabular-nums
    line-height: 1.4

  .kf-thumb
    flex-shrink: 0
    width: 66px
    height: 40px
    border-radius: var(--radius-sm)
    background: #000
    object-fit: cover

  .kf-text
    display: flex
    flex: 1
    flex-direction: column
    gap: 2px
    min-width: 0

  .kf-title
    overflow: hidden
    font-size: var(--fs-sm)
    font-weight: 600
    line-height: 1.3
    text-overflow: ellipsis
    white-space: nowrap

  .kf-sub
    overflow: hidden
    color: var(--c-muted)
    font-size: 11.5px
    line-height: 1.3
    text-overflow: ellipsis
    white-space: nowrap

  .kf-gacha
    display: inline-flex
    flex-shrink: 0
    align-items: center
    gap: 4px
    padding: 5px 8px
    font-size: var(--fs-xs)
    white-space: nowrap

  .bridge
    display: flex
    flex-direction: column
    align-items: stretch
    padding-left: var(--sp-4)

  .stem
    width: 1px
    height: 10px
    margin-left: 16px
    background: var(--c-border)

  .bridge-btn
    display: inline-flex
    align-items: center
    justify-content: center
    gap: var(--sp-1)
    min-height: 36px
    padding: var(--sp-1) var(--sp-3)
    border: 1px dashed var(--c-accent)
    border-radius: var(--radius-md)
    background: var(--c-accent-subtle)
    color: var(--c-accent-ink)
    font-size: var(--fs-xs)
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
    background: var(--c-surface-raised)

    &.confirmed
      border-color: var(--c-border)

    &.selected
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)

    &.playing
      border-color: var(--c-accent)

  .cut-main
    display: flex
    flex: 1
    align-items: center
    gap: 10px
    min-width: 0
    padding: 8px 10px
    border: none
    background: transparent
    color: inherit
    text-align: left
    cursor: pointer

  .cut-thumb
    flex-shrink: 0
    width: 60px
    height: 36px
    border-radius: var(--radius-sm)
    background: #000
    object-fit: cover

  .cut-icon
    display: flex
    flex-shrink: 0
    align-items: center
    justify-content: center
    width: 34px
    height: 34px
    color: var(--c-muted)

  .cut-text
    display: flex
    flex: 1
    flex-direction: column
    gap: 3px
    min-width: 0

  .cut-head
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: 5px
    font-size: 11.5px

  .cut-tag
    color: var(--c-on-surface)
    font-weight: 600
    font-variant-numeric: tabular-nums

  .cut-ok-chip
    display: inline-flex
    align-items: center
    gap: 3px
    padding: 0 6px
    border-radius: var(--radius-full)
    background: var(--c-accent-subtle)
    color: var(--c-accent-ink)
    font-size: 11px
    font-weight: 600
    line-height: 1.5

  .cut-star
    display: inline-flex
    color: var(--c-accent-ink)

  .cut-spinner
    width: 10px
    height: 10px
    margin: 0

  .cut-clock
    display: inline-flex
    align-items: center
    color: var(--c-muted)
    font-size: 11px

  .review-dot
    width: 7px
    height: 7px
    border-radius: var(--radius-full)
    background: var(--c-accent)

  .cut-badge, .cut-count
    padding: 0 6px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    color: var(--c-muted)
    font-size: 11px
    font-variant-numeric: tabular-nums

  .cut-line
    overflow: hidden
    color: var(--c-muted)
    font-size: var(--fs-xs)
    text-overflow: ellipsis
    white-space: nowrap

    &.busy
      color: var(--c-accent-ink)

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
    justify-content: center
    gap: 6px
    width: 100%
    min-height: 40px
    padding: var(--sp-2) var(--sp-3)
    border: 1px dashed var(--c-border)
    border-radius: var(--radius-md)
    background: transparent
    color: var(--c-muted)
    font-family: inherit
    font-size: var(--fs-xs)
    font-weight: 500
    cursor: pointer

    &:hover
      border-color: var(--c-accent)
      background: var(--c-hover-1)
      color: var(--c-on-surface)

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
