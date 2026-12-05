<script lang="ts">
  import type { HTMLButtonAttributes } from "svelte/elements";

  import type { Job } from "./api";
  import Icon from "./Icon.svelte";
  import { gripName } from "./order";
  import { menuOpener, middleClick } from "./press";
  import { dropsJob, made as hasMade, takeFile, tally, viewed } from "./takes";
  import { kindName, status, type Timed } from "./view";
  import {
    isMilestone,
    needsReview,
    rowActivity,
    takeBadges,
  } from "./workbench";

  let {
    job,
    now,
    usual,
    number,
    grip,
    reordering = false,
    fixed = false,
    held = false,
    selected = false,
    playing = false,
    onselect,
    onfrom,
    ondiscard,
    onmenu,
  }: {
    job: Job;
    /** The time, in seconds since the epoch. */
    now: number;
    /** How long a take of this job made the same way as `made` usually takes to generate. */
    usual: (made: Timed | Job) => number | null;
    /** Which of the videos an export joins this is, from 1; `null` for a job that is none of them. */
    number: number | null;
    /** What the grip does when it is taken or a key is pressed on it: the list owns the order. */
    grip: HTMLButtonAttributes;
    /** Reorder mode is active: left-edge drag grip and sequence number are shown. */
    reordering?: boolean;
    /** There is no other job to change places with. */
    fixed?: boolean;
    /** This is the row that is being dragged. */
    held?: boolean;
    /** This job is currently selected in the right-hand detail stage. */
    selected?: boolean;
    /** This video is the one on the stage where the videos are played one after the other. */
    playing?: boolean;
    /** Selects this job to inspect and act on in the detail stage. */
    onselect: () => void;
    /** Play the videos one after the other from this one on. Given while they are being played. */
    onfrom?: () => void;
    /** Delete the job of one take at once, without a question: its row was middle-clicked. */
    ondiscard: () => void;
    /** Opens the row context menu (right click, long press, Shift+F10). */
    onmenu?: (anchor: HTMLElement, at?: { x: number; y: number }) => void;
  } = $props();

  const standing = $derived(status(job, now, usual(job)));
  const count = $derived(tally(job));
  const at = $derived(viewed(job, null));
  const atMade = $derived(hasMade(at));
  const activity = $derived(rowActivity(job));
  const atRendering = $derived(
    at.phase === "waiting" || at.phase === "generating",
  );
  const atQueued = $derived(at.phase === "queued" || at.phase === "writing");
  const still = $derived(job.kind === "still");
  const milestone = $derived(isMilestone(job));
  const waitingReview = $derived(needsReview(job));
  const badges = $derived(takeBadges(at));
  const stepsCount = $derived(1 + (job.steps?.length ?? 0));
  const made = $derived(takeFile(job, at.n));
</script>

<li
  class="job"
  class:reordering
  class:held
  class:selected
  class:playing
  class:milestone
  id={`job-${job.id}`}
  data-phase={job.phase}
  data-milestone={milestone ? "true" : undefined}
>
  {#if reordering}
    <div class="rail">
      <button
        class="grip"
        type="button"
        data-grip={job.id}
        aria-label={gripName(number)}
        title={fixed
          ? undefined
          : "つかんで動かす（上下の矢印キーでも動きます）"}
        disabled={fixed}
        {...grip}
      >
        <span class="face">
          {#if number !== null}
            <span class="number">{number}</span>
          {/if}
          <Icon name="grip-vertical" />
        </span>
      </button>
    </div>
  {/if}

  <button
    class="toggle"
    type="button"
    aria-current={selected ? "true" : undefined}
    aria-labelledby={count
      ? `kind-${job.id} line-${job.id} count-${job.id}`
      : `kind-${job.id} line-${job.id}`}
    title={dropsJob(job)
      ? "中クリックで削除・右クリックでメニュー"
      : "右クリックでメニュー"}
    onclick={onselect}
    use:middleClick={() => {
      if (dropsJob(job)) {
        ondiscard();
      }
    }}
    use:menuOpener={(node, at) => onmenu?.(node, at)}
  ></button>

  {#if atMade && still}
    <img class="thumb" src={made} alt="" loading="lazy" />
  {:else if atMade}
    <!-- svelte-ignore a11y_media_has_caption -->
    <video class="thumb" src={made} playsinline preload="metadata" muted
    ></video>
  {/if}

  <span class="kind">
    <Icon name={still ? "image" : "film"} />
    <span class="hidden" id={`kind-${job.id}`}>{kindName(job.kind)}</span>
  </span>

  <div class="line" id={`line-${job.id}`}>
    {#if standing.text}
      <p
        class="state-line"
        class:danger={standing.tone === "danger"}
        class:busy={atRendering}
        role="status"
      >
        {#if atRendering}
          <span class="spinner" aria-hidden="true"></span>
        {:else if atQueued}
          <span class="clock-mark" aria-hidden="true">
            <Icon name="clock" />
          </span>
        {:else if standing.tone === "danger"}
          <Icon name="alert-triangle" />
        {/if}
        <span>{standing.text}</span>
      </p>
    {/if}
    {#if stepsCount > 1}
      <p class="words stepped">
        <span class="first">{job.instruction}</span>
        <span class="more">（ほか {stepsCount - 1} 段）</span>
      </p>
    {:else}
      <p class="words">{job.instruction || job.setting}</p>
    {/if}
  </div>

  <div class="marks">
    {#if onfrom && number !== null}
      <button
        class="sign from"
        type="button"
        aria-label="この動画から再生する"
        title="この動画から再生する"
        aria-current={playing ? "true" : undefined}
        onclick={onfrom}
      >
        <Icon name={playing ? "play-filled" : "play"} />
      </button>
    {/if}
    {#if badges.length > 0 && !count}
      <span class="mini-badge" aria-hidden="true">{badges[0]}</span>
    {/if}
    {#if job.between && !milestone}
      <span class="mini-badge cut-pill" title="絵コンテの本動画カット"
        >カット</span
      >
    {/if}
    {#if milestone}
      <span
        class="star-mark"
        title="絵コンテ採用済み"
        aria-label="絵コンテ採用済み"
      >
        <Icon name="star-filled" />
      </span>
    {:else if activity === "done"}
      <span
        class="review-dot"
        title={waitingReview ? "選別待ち" : "完了"}
        aria-hidden="true"
      ></span>
    {/if}
    {#if count}
      <span class="count" title={count.name}>
        {#if !standing.text}
          {#if activity === "rendering"}
            <span class="spinner" aria-hidden="true"></span>
          {:else if activity === "queued"}
            <span class="clock-mark" title="順番待ち" aria-hidden="true">
              <Icon name="clock" />
            </span>
          {/if}
        {/if}
        <span class="tally" aria-hidden="true">{count.text}</span>
        <span class="hidden" id={`count-${job.id}`}>{count.name}</span>
      </span>
    {/if}
    <span class="chevron" aria-hidden="true">
      <Icon name="chevron-right" />
    </span>
  </div>
</li>

<style lang="sass">
  .job
    display: grid
    grid-template-columns: auto auto minmax(0, 1fr) auto
    grid-template-rows: 62px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface-raised)
    overflow: hidden
    scroll-margin: calc(var(--header-h) + var(--subheader-h) + var(--stuck, 0px) + var(--sp-4)) 0 var(--sp-3)

    &.reordering
      grid-template-columns: 36px auto auto minmax(0, 1fr) auto

    &.held
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)

    &.selected
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)

    &.playing
      border-color: var(--c-accent)

  .rail
    display: flex
    flex-direction: column
    grid-area: 1 / 1 / 2 / 2

    > button
      border: none
      border-right: 1px solid var(--c-border)

  .grip
    display: flex
    flex: 1
    flex-direction: column
    align-items: center
    padding: 0
    background: transparent
    color: var(--c-muted)
    cursor: grab
    touch-action: none
    user-select: none

    &:hover:not(:disabled)
      background: var(--c-hover-1)

    &:focus-visible
      outline-offset: -2px

    &:disabled
      cursor: default

      :global(.icon)
        opacity: 0.5

  .face
    display: flex
    flex-direction: column
    align-items: center
    justify-content: center
    gap: var(--sp-1)
    height: 62px

  .held .grip
    cursor: grabbing

  .number
    color: var(--c-on-surface)
    font-size: var(--fs-xs)
    font-variant-numeric: tabular-nums
    line-height: 1.4

  .toggle
    grid-area: 1 / 1 / 2 / -1
    padding: 0
    border: none
    background: transparent
    cursor: pointer

    &:hover
      background: var(--c-hover-1)

    &:focus-visible
      outline-offset: -2px

  .reordering .toggle
    grid-column: 2 / -1

  .thumb, .kind, .line
    pointer-events: none

  .thumb
    grid-area: 1 / 1 / 2 / 2
    align-self: center
    width: auto
    max-width: 64px
    height: 44px
    margin-left: var(--sp-2)
    border-radius: var(--radius-sm)
    background: #000
    object-fit: cover

  .reordering .thumb
    grid-column: 2 / 3

  .kind
    display: flex
    grid-area: 1 / 2 / 2 / 3
    align-self: center
    margin-left: var(--sp-2)
    color: var(--c-on-surface)
    font-size: var(--fs-md)

  .reordering .kind
    grid-column: 3 / 4

  .line
    display: flex
    flex-direction: column
    grid-area: 1 / 3 / 2 / 4
    align-self: center
    min-width: 0
    padding: var(--sp-2) var(--sp-1) var(--sp-2) var(--sp-3)

  .reordering .line
    grid-column: 4 / 5

  .words, .state-line span
    overflow: hidden
    text-overflow: ellipsis
    white-space: nowrap

  .state-line span
    min-width: 0

  p
    margin: 0

  .state-line
    display: flex
    align-items: center
    gap: var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-sm)
    font-variant-numeric: tabular-nums

    .spinner
      flex-shrink: 0
      margin-right: 0

    &.busy
      color: var(--c-on-surface)

    &.danger
      color: var(--c-danger)

  .words
    overflow-wrap: anywhere
    font-size: var(--fs-sm)
    font-weight: 500
    line-height: 1.45

  .words.stepped
    display: flex
    min-width: 0

    .first
      min-width: 0
      overflow: hidden
      text-overflow: ellipsis

    .more
      flex-shrink: 0
      color: var(--c-muted)

  .marks
    display: flex
    align-items: center
    gap: var(--sp-1)
    grid-area: 1 / 4 / 2 / 5
    align-self: center
    margin-right: var(--sp-1)
    pointer-events: none

    > button
      pointer-events: auto

  .reordering .marks
    grid-column: 5 / 6

  .sign, .chevron
    display: flex
    flex-shrink: 0
    align-items: center
    justify-content: center
    width: 32px
    height: 36px

  .sign
    width: 36px
    padding: 0
    border: none
    border-radius: var(--radius-sm)
    background: transparent
    cursor: pointer

    &:hover
      background: var(--c-hover-1)

    &:focus-visible
      outline-offset: -2px

  .chevron
    color: var(--c-muted)

  .from
    color: var(--c-muted)

    &[aria-current]
      color: var(--c-accent-ink)

  .star-mark
    display: inline-flex
    align-items: center
    color: var(--c-accent-ink)
    font-size: var(--fs-sm)

  .clock-mark
    display: inline-flex
    flex-shrink: 0
    align-items: center
    color: var(--c-muted)
    font-size: var(--fs-xs)

  .review-dot
    width: 8px
    height: 8px
    border-radius: var(--radius-full)
    background: var(--c-accent)
    flex-shrink: 0

  .mini-badge
    padding: 1px 6px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    color: var(--c-muted)
    font-size: var(--fs-xs)
    font-variant-numeric: tabular-nums
    white-space: nowrap

  .count
    display: flex
    align-items: center
    gap: var(--sp-1)
    padding: 0 var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    color: var(--c-muted)
    font-size: var(--fs-xs)
    font-variant-numeric: tabular-nums
    line-height: 1.5
    white-space: nowrap

    .spinner
      width: 10px
      height: 10px
      margin: 0

    .clock-mark
      font-size: 11px

  .hidden
    position: absolute
    width: 1px
    height: 1px
    overflow: hidden
    clip-path: inset(50%)
    white-space: nowrap
</style>
