<script lang="ts">
  import { tick } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";

  import type { Job } from "./api";
  import Icon from "./Icon.svelte";
  import { gripName, pauseHint, pauseName } from "./order";
  import {
    frameAt,
    frameCount,
    frameName,
    frameTime,
    madeWith,
    status,
    thumbName,
    when,
  } from "./view";

  let {
    job,
    now,
    usual,
    fps,
    number,
    grip,
    fixed = false,
    held = false,
    small = false,
    pauseSeconds,
    playing = false,
    stills = false,
    onfrom,
    onpause,
    onframe,
    onuse,
    onagain,
    onedit,
    oncancel,
    ondelete,
    onmove,
  }: {
    job: Job;
    /** The time, in seconds since the epoch. */
    now: number;
    /** How long a video of this length usually takes to generate. */
    usual: number | null;
    /** Frames per second of the video. */
    fps: number;
    /** Which of the videos an export joins this is, from 1; `null` for a job that is none of them. */
    number: number | null;
    /** What the grip does when it is taken or a key is pressed on it: the list owns the order. */
    grip: HTMLButtonAttributes;
    /** There is no other job to change places with. */
    fixed?: boolean;
    /** This is the row that is being dragged. */
    held?: boolean;
    /** A row is being dragged: every job is folded into its row, so that the places are near each other. */
    small?: boolean;
    /** How long the joined video pauses after a video that asks for it, in seconds. */
    pauseSeconds: number;
    /** This video is the one on the stage where the videos are played one after the other. */
    playing?: boolean;
    /** Play the videos one after the other from this one on. Given while they are being played. */
    onfrom?: () => void;
    /** The joined video is to pause after this video, or not to. */
    onpause: (pause: boolean) => void;
    /** The desk makes stills: a frame can become the picture a still changes. */
    stills?: boolean;
    /** The frame the video shows was cut out, to be one end of the next video, or the picture the next still changes. */
    onframe: (end: "first" | "last" | "base", file: File) => void;
    /** The still the job made is used next: changed once more, or as a picture of the next video. */
    onuse: (as: "base" | "first" | "last" | "ref") => void;
    /** Order the same thing once more. */
    onagain: () => void;
    /** Put the job's words (or its written prompt) back into the form. */
    onedit: (words: "instruction" | "prompt") => void;
    oncancel: () => void;
    ondelete: () => void;
    /** Put the job under another label. */
    onmove: () => void;
  } = $props();

  /** The job was opened with its row. Every job begins folded, and is not opened by itself. */
  let open = $state(false);
  /** What the job holds is shown under its row: it is open, and no row is being dragged. */
  const shown = $derived(open && !small);

  /** Opens the job, or folds it into its row. A video that is folded stops. */
  function toggle() {
    open = !open;
    if (!open) {
      video?.pause();
    }
  }

  const standing = $derived(status(job, now, usual));
  const with_ = $derived(madeWith(job));
  const finished = $derived(
    ["done", "failed", "cancelled"].includes(job.phase),
  );
  const still = $derived(job.kind === "still");
  /** Where the still the job made is fetched from. */
  const made = $derived(`/api/jobs/${job.id}/still`);
  /** What the still is used as next is being chosen. */
  let using = $state(false);
  let uses = $state<HTMLElement | undefined>();

  /** Opens what the still can be used as next, or closes it. Its choices stand before what opens them: the focus goes on to the first. */
  async function toggleUse() {
    using = !using;
    if (using) {
      await tick();
      uses?.querySelector("button")?.focus();
    }
  }
  const pictures = $derived(
    [
      job.pictures.base && {
        label: "元の絵",
        file: job.pictures.base.file,
      },
      job.pictures.first && {
        label: "最初の絵",
        file: job.pictures.first.file,
      },
      job.pictures.last && { label: "最後の絵", file: job.pictures.last.file },
      ...job.pictures.refs.map((picture, n) => ({
        label: `設定画 ${n + 1}`,
        file: picture.file,
      })),
    ].filter((picture) => picture !== null),
  );

  let video = $state<HTMLVideoElement | undefined>();
  let cutting = $state(false);
  let time = $state(0);
  let duration = $state(0);
  const total = $derived(frameCount(duration, fps));
  const frame = $derived(frameAt(time, fps, total));

  /** Stops the video on `to` (a frame, from 1). The seek also loads the frame when only the header was read. */
  function show(to: number) {
    if (video) {
      video.pause();
      video.currentTime = frameTime(Math.min(Math.max(to, 1), total), fps);
    }
  }

  function toggleCut() {
    cutting = !cutting;
    if (cutting) {
      show(frame);
    }
  }

  /** Resolves once the frame the video stopped on is there to be drawn. */
  function settled(element: HTMLVideoElement): Promise<void> {
    const there = () => !element.seeking && element.readyState >= 2;
    if (there()) {
      return Promise.resolve();
    }
    return new Promise((resolve) => {
      const events = ["seeked", "loadeddata", "canplay"];
      const check = () => {
        if (there()) {
          events.forEach((name) => element.removeEventListener(name, check));
          resolve();
        }
      };
      events.forEach((name) => element.addEventListener(name, check));
    });
  }

  /** Cuts the frame on screen out as a PNG, at the size the video was made in. */
  async function cut(end: "first" | "last" | "base") {
    if (!video) {
      return;
    }
    video.pause();
    await settled(video);
    const canvas = document.createElement("canvas");
    canvas.width = video.videoWidth;
    canvas.height = video.videoHeight;
    canvas.getContext("2d")?.drawImage(video, 0, 0);
    const name = frameName(job.id, frame);
    canvas.toBlob((blob) => {
      if (blob) {
        onframe(end, new File([blob], name, { type: "image/png" }));
      }
    }, "image/png");
  }
</script>

<li
  class="job"
  class:open={shown}
  class:held
  class:playing
  id={`job-${job.id}`}
  data-phase={job.phase}
>
  <div class="rail">
    <button
      class="grip"
      type="button"
      data-grip={job.id}
      aria-label={gripName(number)}
      title={fixed ? undefined : "つかんで動かす（上下の矢印キーでも動きます）"}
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

  <!-- The row opens the job and folds it: all of it but the grip and the marks is this
       button, which lies under the words and the picture. It is called by what the row says. -->
  <button
    class="toggle"
    type="button"
    aria-expanded={shown}
    aria-labelledby={`line-${job.id}`}
    onclick={toggle}
  ></button>
  <div class="line" id={`line-${job.id}`}>
    {#if standing.text}
      <p
        class="state-line"
        class:danger={standing.tone === "danger"}
        class:busy={standing.tone === "busy"}
        role="status"
      >
        {#if standing.tone === "busy"}
          <span class="spinner" aria-hidden="true"></span>
        {:else if standing.tone === "danger"}
          <Icon name="alert-triangle" />
        {/if}
        <span>{standing.text}</span>
      </p>
    {/if}
    <p class="words">{job.instruction}</p>
    {#if shown && !finished && job.gist}
      <p class="gist">{job.gist}</p>
    {/if}
  </div>
  <div class="marks">
    {#if number !== null}
      <button
        class="sign pause"
        type="button"
        aria-pressed={job.pause}
        aria-label={pauseName(pauseSeconds)}
        title={pauseHint(job.pause, pauseSeconds)}
        onclick={() => onpause(!job.pause)}
      >
        <Icon name={job.pause ? "pause" : "chevrons-down"} />
      </button>
    {/if}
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
    <span class="chevron" aria-hidden="true">
      <Icon name={shown ? "chevron-up" : "chevron-down"} />
    </span>
  </div>

  {#if job.phase === "done" && still}
    {#if shown}
      <a class="still" href={made} target="_blank" rel="noreferrer">
        <img src={made} alt="出来た静止画（別の窓で開く）" loading="lazy" />
      </a>
      {#if using}
        <div
          class="cut"
          role="group"
          aria-label="この静止画を次に使う"
          bind:this={uses}
        >
          <span class="ends">
            {#if stills}
              <button class="btn" type="button" onclick={() => onuse("base")}>
                元の絵にする
              </button>
            {/if}
            <button class="btn" type="button" onclick={() => onuse("first")}>
              最初の絵にする
            </button>
            <button class="btn" type="button" onclick={() => onuse("last")}>
              最後の絵にする
            </button>
            <button class="btn" type="button" onclick={() => onuse("ref")}>
              設定画にする
            </button>
          </span>
        </div>
      {/if}
    {:else}
      <img class="thumb" src={made} alt="" loading="lazy" />
    {/if}
  {:else if job.phase === "done"}
    <!-- one video, the small picture of the folded row or the player of the open job: it
         keeps where it was as the job is opened and folded -->
    <!-- svelte-ignore a11y_media_has_caption -->
    <video
      class={[job.shape, !shown && "thumb"]}
      src={`/api/jobs/${job.id}/video`}
      controls={shown}
      loop
      playsinline
      preload="metadata"
      bind:this={video}
      bind:currentTime={time}
      bind:duration
    ></video>
    {#if cutting && shown}
      <div class="cut" role="group" aria-label="コマを切り出す">
        <button
          class="icon-btn"
          type="button"
          aria-label="前のコマ"
          title="前のコマ"
          disabled={frame <= 1}
          onclick={() => show(frame - 1)}
        >
          <Icon name="chevron-left" />
        </button>
        <output class="at" aria-label="コマ">{frame} / {total}</output>
        <button
          class="icon-btn"
          type="button"
          aria-label="次のコマ"
          title="次のコマ"
          disabled={frame >= total}
          onclick={() => show(frame + 1)}
        >
          <Icon name="chevron-right" />
        </button>
        <span class="ends">
          <button class="btn" type="button" onclick={() => void cut("first")}>
            最初の絵にする
          </button>
          <button class="btn" type="button" onclick={() => void cut("last")}>
            最後の絵にする
          </button>
          {#if stills}
            <button class="btn" type="button" onclick={() => void cut("base")}>
              静止画にする
            </button>
          {/if}
        </span>
      </div>
    {/if}
  {/if}

  {#if shown}
    <div class="body">
      <div class="foot">
        <span class="meta">
          {when(job.created_unix, new Date(now * 1000))}・{still
            ? "静止画"
            : `${job.seconds} 秒`}
        </span>
        {#each pictures as picture (picture.file)}
          <img
            class="used"
            src={`/api/jobs/${job.id}/pictures/${thumbName(picture.file)}`}
            alt={picture.label}
            title={picture.label}
          />
        {/each}
        <span class="actions">
          <button
            class="icon-btn"
            type="button"
            aria-label="ラベルを移す"
            title="ラベルを移す"
            onclick={onmove}
          >
            <Icon name="tag" />
          </button>
          {#if job.phase === "done" && still}
            <button
              class="icon-btn"
              type="button"
              aria-label="次に使う"
              title="次に使う"
              aria-expanded={using}
              onclick={() => void toggleUse()}
            >
              <Icon name="corner-up-right" />
            </button>
            <a
              class="icon-btn"
              href={`${made}?download`}
              download={`${job.id}.png`}
              aria-label="保存する"
              title="保存する"
            >
              <Icon name="download" />
            </a>
          {:else if job.phase === "done"}
            <button
              class="icon-btn"
              type="button"
              aria-label="コマを切り出す"
              title="コマを切り出す"
              aria-expanded={cutting}
              onclick={toggleCut}
            >
              <Icon name="scissors" />
            </button>
          {/if}
          {#if finished}
            <button
              class="icon-btn"
              type="button"
              aria-label="同じ内容でもう一度作る"
              title="同じ内容でもう一度作る"
              onclick={onagain}
            >
              <Icon name="refresh-cw" />
            </button>
            <button
              class="icon-btn"
              type="button"
              aria-label="直して作る"
              title="直して作る"
              onclick={() => onedit("instruction")}
            >
              <Icon name="pencil" />
            </button>
            <button
              class="icon-btn danger"
              type="button"
              aria-label="消す"
              title="消す"
              onclick={ondelete}
            >
              <Icon name="trash" />
            </button>
          {:else}
            <button class="btn" type="button" onclick={oncancel}>止める</button>
          {/if}
        </span>
      </div>

      {#if job.failure || job.prompt || job.gist || with_}
        <details>
          <summary>詳しく</summary>
          {#if job.failure}
            <p class="reason">{job.failure.message}</p>
          {/if}
          {#if finished && job.gist}
            <p class="said">{job.gist}</p>
          {/if}
          {#if job.prompt}
            <pre>{job.prompt}</pre>
          {/if}
          {#if with_}
            <div class="detail-foot">
              <span class="meta made">{with_}</span>
              {#if finished && job.prompt}
                <button
                  class="btn"
                  type="button"
                  onclick={() => onedit("prompt")}
                >
                  この prompt を直して作る
                </button>
              {/if}
            </div>
          {/if}
        </details>
      {/if}
    </div>
  {/if}
</li>

<style lang="sass">
  // A job is folded into one row: the grip at its left edge, then a small picture, what it
  // says and its marks. Open, what it holds lies under the row: the video or the still, the
  // frame that is cut out, and the foot. The grip runs down the whole of the left edge.
  .job
    display: grid
    grid-template-columns: 36px auto minmax(0, 1fr) auto
    // the row is 64px high with the border, folded or open
    grid-template-rows: minmax(62px, auto) auto auto auto
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface-raised)
    overflow: hidden
    // a job that is brought into view is not left under the header, nor under a stage that
    // stays in sight above the list (--stuck)
    scroll-margin: calc(var(--header-h) + var(--stuck, 0px) + var(--sp-3)) 0 var(--sp-3)

    &.held
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)

    // the video that is on the stage where the videos are played one after the other
    &.playing
      border-color: var(--c-accent)

  .rail
    display: flex
    flex-direction: column
    grid-area: 1 / 1 / -1 / 2

    // the line between the rail and the rest belongs to the grip, which is 36px wide
    > button
      border: none
      border-right: 1px solid var(--c-border)

  // What the grip shows stands in the middle of the row, and stays there as the job opens.
  .grip
    display: flex
    flex: 1
    flex-direction: column
    align-items: center
    padding: 0
    background: transparent
    color: var(--c-muted)
    cursor: grab
    // a finger on the grip moves the job, not the page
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

  // The row itself, under what it says and its small picture: pressed anywhere but on the
  // grip and the marks, it opens the job or folds it.
  .toggle
    grid-area: 1 / 2 / 2 / -1
    padding: 0
    border: none
    background: transparent
    cursor: pointer

    &:hover
      background: var(--c-hover-1)

    &:focus-visible
      outline-offset: -2px

  // What lies over the row lets a press through to it.
  .thumb, .line
    pointer-events: none

  // Where the job stands and what it was ordered with: a line each, cut short, while it is
  // folded; all of the words once it is open.
  .line
    display: flex
    flex-direction: column
    grid-area: 1 / 3 / 2 / 4
    align-self: center
    min-width: 0
    padding: var(--sp-2) var(--sp-3)

  .open .line
    gap: var(--sp-1)

  .job:not(.open)
    .words, .state-line span
      overflow: hidden
      text-overflow: ellipsis
      white-space: nowrap

    .state-line span
      min-width: 0

  // The marks at the end of the row, and the chevron that tells whether the job is open.
  // They stand in the middle of the folded row, and stay there as the job opens.
  .marks
    display: flex
    grid-area: 1 / 4 / 2 / 5
    align-self: start
    margin: 13px var(--sp-1) 0 0
    pointer-events: none

    > button
      pointer-events: auto

  .sign, .chevron
    display: flex
    flex-shrink: 0
    align-items: center
    justify-content: center
    width: 36px
    height: 36px

  .sign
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

  // Where the video ends: whether the joined video pauses there, or goes straight on. Told
  // by the icon; the one that goes on is fainter as well.
  .pause
    color: var(--c-on-surface)

    &[aria-pressed="false"]
      color: var(--c-muted)

  // Plays the videos one after the other from this one on. The one that is on the stage is
  // told by the filled icon; it has the accent as well.
  .from
    color: var(--c-muted)

    &[aria-current]
      color: var(--c-accent)

  // The small picture of a folded row: the first frame of the video, or the still.
  .thumb
    grid-area: 1 / 2 / 2 / 3
    align-self: center
    width: auto
    max-width: 82px
    height: 46px
    margin-left: var(--sp-2)
    border-radius: var(--radius-sm)
    background: #000
    object-fit: cover

  // A narrow row keeps its room for the words.
  @media (max-width: 359.98px)
    .thumb
      display: none

  video:not(.thumb), .still
    grid-area: 2 / 2 / 3 / -1

  video
    display: block

    &:not(.thumb)
      width: 100%
      max-height: 70vh
      background: #000

    &.wide
      aspect-ratio: 16 / 9

    &.tall
      aspect-ratio: 9 / 16

    &.square
      aspect-ratio: 1

  // The still a job made: all of it, in the shape it has, as wide as the job. It opens in a
  // window of its own at its full size.
  .still
    display: block
    background: #000

    img
      display: block
      width: 100%
      max-height: 70vh
      object-fit: contain

    &:focus-visible
      outline-offset: -2px

  .cut
    display: flex
    flex-wrap: wrap
    grid-area: 3 / 2 / 4 / -1
    align-items: center
    gap: var(--sp-1)
    padding: var(--sp-2) var(--sp-3)
    border-bottom: 1px solid var(--c-border)

    .at
      min-width: 5.5em
      color: var(--c-muted)
      font-size: var(--fs-sm)
      font-variant-numeric: tabular-nums
      text-align: center

    .ends
      display: flex
      flex-wrap: wrap
      gap: var(--sp-2)
      margin-left: auto

  .body
    display: flex
    flex-direction: column
    grid-area: 4 / 2 / 5 / -1
    gap: var(--sp-2)
    padding: var(--sp-2) var(--sp-3) var(--sp-3)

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
    font-size: var(--fs-md)
    line-height: 1.5

  .gist
    overflow-wrap: anywhere
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .foot
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)

  .meta
    color: var(--c-muted)
    font-size: var(--fs-xs)
    font-variant-numeric: tabular-nums
    white-space: nowrap

  // what the job was made with: a long name of a model wraps
  .made
    min-width: 0
    overflow-wrap: anywhere
    white-space: normal

  .used
    width: 48px
    height: 30px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    object-fit: cover

  .actions
    display: flex
    gap: var(--sp-1)
    margin-left: auto

  details
    color: var(--c-muted)
    font-size: var(--fs-sm)

    summary
      width: fit-content
      cursor: pointer

  .reason
    margin-top: var(--sp-2)
    overflow-wrap: anywhere
    color: var(--c-danger)

  .said
    margin-top: var(--sp-2)
    overflow-wrap: anywhere

  pre
    margin: var(--sp-2) 0 0
    padding: var(--sp-2)
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    color: var(--c-on-surface)
    font-family: inherit
    font-size: var(--fs-xs)
    line-height: 1.6
    white-space: pre-wrap
    overflow-wrap: anywhere

  .detail-foot
    display: flex
    flex-wrap: wrap
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)
    margin-top: var(--sp-2)
</style>
