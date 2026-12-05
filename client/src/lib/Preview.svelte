<script lang="ts">
  import { untrack } from "svelte";

  import Icon from "./Icon.svelte";
  import {
    finished,
    fitted,
    neighbour,
    spotAt,
    spotText,
    timeOf,
    timeline,
    type Timeline,
  } from "./preview";
  import { clock } from "./view";

  let {
    videos,
    sources = {},
    blocked,
    current = $bindable(null),
    onexport,
    onclose,
  }: {
    /** The ids of the videos that play, in the order an export joins them. */
    videos: string[];
    /** Where each video is served, by its id: the file of the take its job uses. */
    sources?: Record<string, string>;
    /** Why the videos cannot be joined for download now; `null` when they can. */
    blocked: string | null;
    /** The id of the video on the stage; `null` until one is there. */
    current?: string | null;
    onexport: () => void;
    onclose: () => void;
  } = $props();

  /** How far one press of an arrow key moves the whole, in seconds. */
  const STEP = 1;

  /** What the header of a video tells: how long it is, and the size of its pictures. */
  interface Facts {
    seconds: number;
    width: number;
    height: number;
  }

  /** What the header of each video told, by where it is served: a job that uses another take is another file. */
  let facts = $state<Record<string, Facts>>({});
  /** A video could not be read. */
  let broken = $state(false);
  /** The whole was there once: it has begun to play. */
  let begun = $state(false);
  /**
   * The whole. It is there once the length of every video is known. From then on a video
   * that comes new to the list joins it when its length is known, and what plays is not
   * held up for it.
   */
  const line = $derived.by(() => {
    const read = videos.filter((id) => source(id) in facts);
    if (!begun && read.length < videos.length) {
      return null;
    }
    return timeline(
      read,
      Object.fromEntries(read.map((id) => [id, facts[source(id)].seconds])),
    );
  });
  /** The frame every video is shown in: the first video's, as in the joined video. */
  const frame = $derived(
    videos.length > 0 ? (facts[source(videos[0])] ?? null) : null,
  );

  // The stage is a canvas: the picture of the video that plays is drawn on it every frame
  // of the page, in the frame of the joined video. The videos themselves are two screens
  // that do not show: the one in front plays, the other holds the beginning of the next
  // one, read and ready. So the first picture of the next video is on the stage in the
  // very frame the one before ends. Two videos laid on each other, the next brought to the
  // front, left the last picture standing for up to a fifth of a second, until the browser
  // had put the pictures of the next one together with the page.
  let canvas = $state<HTMLCanvasElement | undefined>();
  let screens = $state<(HTMLVideoElement | undefined)[]>([
    undefined,
    undefined,
  ]);
  let front = $state(0);
  /** Where the video each screen holds is served. */
  const held: (string | null)[] = [null, null];
  /** Which of the videos is on the stage. */
  let index = $state(0);
  /** Where the whole stands, in seconds. */
  let time = $state(0);
  /** The whole is to play: what the user asked for, whatever the stage is doing. */
  let playing = $state(false);
  /** The whole was played to its end. */
  let ended = $state(false);
  /** A video is being brought to the stage. */
  let waiting = $state(false);
  /** Counts the times a moment was asked for: only the newest one is brought to the stage. */
  let ticket = 0;
  /** The parts the stage was last set up for. */
  let known = "";
  let starter = $state<HTMLButtonElement | undefined>();

  /** Where the video `id` is served. */
  function source(id: string): string {
    return sources[id] ?? `/api/jobs/${id}/video`;
  }

  /** Reads the header of the video served at `url`. */
  function probe(url: string): Promise<Facts> {
    return new Promise((resolve, reject) => {
      const video = document.createElement("video");
      const done = () => {
        video.removeAttribute("src");
        video.load();
      };
      video.preload = "metadata";
      video.onloadedmetadata = () => {
        const fact = {
          seconds: video.duration,
          width: video.videoWidth,
          height: video.videoHeight,
        };
        done();
        if (
          Number.isFinite(fact.seconds) &&
          fact.seconds > 0 &&
          fact.width > 0
        ) {
          resolve(fact);
        } else {
          reject(new Error("not a video"));
        }
      };
      video.onerror = () => {
        done();
        reject(new Error("not read"));
      };
      video.src = url;
    });
  }

  let probing = false;
  /** The player is closed: nothing more is asked for. */
  let closed = false;

  /** Reads the header of every video that is not known yet, one after the other. */
  async function learn() {
    if (probing) {
      return;
    }
    probing = true;
    try {
      for (;;) {
        const next = videos.find((id) => !(source(id) in facts));
        if (!next || closed) {
          return;
        }
        const url = source(next);
        facts[url] = await probe(url);
      }
    } catch {
      broken = true;
    } finally {
      probing = false;
    }
  }

  $effect(() => {
    void videos;
    void sources;
    untrack(() => void learn());
  });

  /** Has screen `n` hold the video `id`. */
  function load(n: number, id: string) {
    const screen = screens[n];
    const url = source(id);
    if (screen && held[n] !== url) {
      held[n] = url;
      screen.src = url;
      screen.load();
    }
  }

  /** Resolves once a screen has read at least `least` of its video (1: the header, 2: the picture it stands on) and is not on its way to another moment. */
  function settled(screen: HTMLVideoElement, least: number): Promise<void> {
    const there = () => !screen.seeking && screen.readyState >= least;
    if (there()) {
      return Promise.resolve();
    }
    return new Promise((resolve, reject) => {
      const events = ["loadedmetadata", "loadeddata", "canplay", "seeked"];
      const leave = () => {
        events.forEach((name) => screen.removeEventListener(name, check));
        screen.removeEventListener("error", fail);
      };
      const check = () => {
        if (there()) {
          leave();
          resolve();
        }
      };
      const fail = () => {
        leave();
        reject(new Error("not read"));
      };
      events.forEach((name) => screen.addEventListener(name, check));
      screen.addEventListener("error", fail);
    });
  }

  /** Starts a screen. A browser that lets nothing play before the user did something leaves the whole stopped. */
  async function start(screen: HTMLVideoElement) {
    screen.playbackRate = 1;
    screen.muted = false;
    try {
      await screen.play();
    } catch (error) {
      if (error instanceof DOMException && error.name === "NotAllowedError") {
        playing = false;
      }
    }
  }

  /** How long before the video on the stage ends the next one is set moving, in seconds: a browser shows the second picture of a video it sets moving later than that picture's time, by about this much. */
  const LEAD = 0.055;
  /** The screen behind the stage was set moving before the video on the stage ended. */
  let launched = false;

  /** Sets the next video moving, without its sound, a moment before the one on the stage ends: when it takes the stage it moves already. */
  function launch() {
    const back = 1 - front;
    const part = line?.parts[index + 1];
    const screen = screens[back];
    if (
      launched ||
      !part ||
      !screen ||
      held[back] !== source(part.id) ||
      screen.readyState < 2 ||
      screen.seeking ||
      screen.currentTime !== 0
    ) {
      return;
    }
    launched = true;
    screen.playbackRate = 1;
    if (screen.paused) {
      screen.play().catch(() => {});
    }
  }

  /** Has the screen behind the stage hold the beginning of the video that plays next. */
  function ahead() {
    const back = 1 - front;
    const part = line?.parts[index + 1];
    const screen = screens[back];
    if (!part || !screen) {
      return;
    }
    launched = false;
    if (held[back] !== source(part.id)) {
      load(back, part.id);
    } else if (screen.currentTime !== 0) {
      screen.currentTime = 0;
    }
    if (playing) {
      arm(screen);
    } else {
      screen.pause();
    }
  }

  /**
   * Sets the screen behind the stage playing, without its sound, at a rate of nothing: it
   * stays on its first picture, and the browser has the file going. A video with sound
   * otherwise takes some hundredths of a second more from being played to moving.
   */
  function arm(screen: HTMLVideoElement) {
    screen.muted = true;
    screen.playbackRate = 0;
    if (screen.paused) {
      screen.play().catch(() => {});
    }
  }

  /** Brings a moment of the whole to the stage, and goes on from there if the whole plays. What is on the stage stays until the new picture is there. */
  async function show(to: number) {
    if (!line) {
      return;
    }
    const mine = ++ticket;
    const spot = spotAt(line, to);
    const part = line.parts[spot.index];
    time = Math.min(Math.max(to, 0), line.total);
    ended = time >= line.total;
    if (ended) {
      playing = false;
    }
    let target = front;
    if (held[front] !== source(part.id)) {
      screens[front]?.pause();
      target = 1 - front;
      load(target, part.id);
    }
    const screen = screens[target];
    if (!screen) {
      return;
    }
    screen.pause();
    waiting = true;
    try {
      await settled(screen, 1);
      if (mine !== ticket) {
        return;
      }
      screen.currentTime = spot.at;
      await settled(screen, 2);
    } catch {
      if (mine === ticket) {
        waiting = false;
        playing = false;
        broken = true;
      }
      return;
    }
    if (mine !== ticket) {
      return;
    }
    front = target;
    index = spot.index;
    waiting = false;
    ahead();
    // a video that stands at its very end is not started: that would play it anew. The
    // next frame of the page finds it over, and goes on from there
    if (playing && !screen.ended) {
      void start(screen);
    }
  }

  /** The video on the stage is over: the next one plays at once, or the whole is at its end. */
  function next() {
    if (!line) {
      return;
    }
    const part = line.parts[index + 1];
    if (!part) {
      playing = false;
      ended = true;
      time = line.total;
      return;
    }
    const back = 1 - front;
    const screen = screens[back];
    const ready =
      screen &&
      held[back] === source(part.id) &&
      screen.readyState >= 2 &&
      !screen.seeking &&
      (launched || screen.currentTime === 0);
    if (!ready) {
      // not read yet: the last picture stays on the stage until it is
      void show(part.start);
      return;
    }
    ticket += 1;
    const old = screens[front];
    front = back;
    index += 1;
    time = part.start;
    void start(screen);
    old?.pause();
    ahead();
  }

  /** Draws the picture of the screen in front on the stage. A screen that has no picture yet leaves what is there. */
  function paint() {
    const screen = screens[front];
    const context = canvas?.getContext("2d");
    if (!canvas || !context || !screen || screen.readyState < 2) {
      return;
    }
    const place = fitted(canvas, {
      width: screen.videoWidth,
      height: screen.videoHeight,
    });
    if (place.x > 0 || place.y > 0) {
      context.fillStyle = "#000";
      context.fillRect(0, 0, canvas.width, canvas.height);
    }
    context.drawImage(screen, place.x, place.y, place.width, place.height);
  }

  /** Every frame of the page: where the whole stands is read off the stage, and what is over gives way to what follows. */
  function follow() {
    const part = line?.parts[index];
    const screen = screens[front];
    if (!part || !screen || waiting || held[front] !== source(part.id)) {
      return;
    }
    time = part.start + Math.min(screen.currentTime, part.seconds);
    if (playing && screen.ended) {
      next();
    } else if (playing && part.seconds - screen.currentTime <= LEAD) {
      launch();
    }
  }

  $effect(() => {
    let handle = requestAnimationFrame(function step() {
      follow();
      paint();
      handle = requestAnimationFrame(step);
    });
    const both = [...screens];
    return () => {
      cancelAnimationFrame(handle);
      ticket += 1;
      closed = true;
      // the screens let go of their videos
      for (const screen of both) {
        screen?.pause();
        screen?.removeAttribute("src");
        screen?.load();
      }
    };
  });

  /** The videos, their order, their lengths or the takes they are of are others than the stage was set up for. */
  function adapt(now: Timeline) {
    const parts = JSON.stringify([
      now.parts,
      now.parts.map((part) => source(part.id)),
    ]);
    if (parts === known) {
      return;
    }
    const first = !begun;
    known = parts;
    begun = true;
    if (first) {
      // opened to be watched: it plays from the beginning
      playing = true;
      void show(0);
      return;
    }
    if (waiting) {
      // a moment was on its way to the stage: that moment, as the whole is now
      void show(time);
      return;
    }
    const at = now.parts.findIndex((part) => source(part.id) === held[front]);
    if (at < 0) {
      // the video on the stage is gone: the one that stands where it stood, from its beginning
      void show(timeOf(now, Math.min(index, now.parts.length - 1), 0));
      return;
    }
    index = at;
    // at its end only if nothing was added behind where the stage stands
    ended = finished(now, at, screens[front]?.ended ?? false);
    ahead();
  }

  $effect(() => {
    const now = line;
    if (now) {
      untrack(() => adapt(now));
    }
  });

  $effect(() => {
    current = line?.parts[index]?.id ?? null;
  });

  $effect(() => {
    starter?.focus({ preventScroll: true });
  });

  function toggle() {
    if (!line) {
      return;
    }
    if (playing) {
      playing = false;
      screens[front]?.pause();
      if (!waiting) {
        // the next video rests as well, at its beginning
        ahead();
      }
      return;
    }
    playing = true;
    if (ended) {
      void show(0);
      return;
    }
    const screen = screens[front];
    if (screen && !waiting && !screen.ended) {
      void start(screen);
      ahead();
    }
  }

  /** Plays from the beginning of the video `id`. */
  export function from(id: string) {
    const part = line?.parts.find((part) => part.id === id);
    if (part) {
      playing = true;
      void show(part.start);
    }
  }

  /** Reads once more what could not be read: the screens are given their videos anew. */
  function again() {
    broken = false;
    held[0] = null;
    held[1] = null;
    void learn();
    if (line) {
      void show(time);
    }
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.altKey || event.ctrlKey || event.metaKey) {
      return;
    }
    const forward = event.key === "ArrowRight" || event.key === "ArrowUp";
    switch (event.key) {
      case " ":
        if (event.target instanceof HTMLButtonElement) {
          // the button under the focus takes it
          return;
        }
        toggle();
        break;
      case "ArrowLeft":
      case "ArrowDown":
      case "ArrowRight":
      case "ArrowUp":
        if (line) {
          // from where the whole is asked to stand, which a press just before may have moved
          void show(
            event.shiftKey
              ? neighbour(line, spotAt(line, time).index, forward ? 1 : -1)
              : time + (forward ? STEP : -STEP),
          );
        }
        break;
      case "Home":
        void show(0);
        break;
      case "End":
        void show(line?.total ?? 0);
        break;
      default:
        return;
    }
    event.preventDefault();
  }
</script>

<!-- The keys of the player are taken where the focus is inside it. Escape closes it from anywhere on the page, which the page sees to. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  class="player"
  role="group"
  aria-label="つないだ動画の再生"
  data-state={!line
    ? broken
      ? "error"
      : "loading"
    : ended
      ? "ended"
      : playing
        ? "playing"
        : "paused"}
  {onkeydown}
>
  <div class="head">
    <button
      class="icon-btn"
      type="button"
      aria-label="閉じる"
      title="閉じる"
      onclick={onclose}
    >
      <Icon name="x" />
    </button>
  </div>

  <!-- A click on the picture is a shorter way to the button below, which the keyboard has. -->
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div
    class="stage"
    style:--w={frame?.width ?? 16}
    style:--h={frame?.height ?? 9}
    onclick={toggle}
  >
    <canvas
      width={frame?.width ?? 16}
      height={frame?.height ?? 9}
      bind:this={canvas}
    ></canvas>
    {#each [0, 1] as n (n)}
      <!-- svelte-ignore a11y_media_has_caption -->
      <video
        class:front={front === n}
        playsinline
        preload="auto"
        bind:this={screens[n]}
      ></video>
    {/each}
    {#if (!line && !broken) || waiting}
      <span class="busy"><span class="spinner" aria-hidden="true"></span></span>
    {/if}
    {#if broken}
      <p class="problem" role="alert">
        <Icon name="alert-triangle" />
        <span>動画を読み込めませんでした</span>
        <button
          class="icon-btn"
          type="button"
          aria-label="もう一度読み込む"
          title="もう一度読み込む"
          onclick={(event) => {
            event.stopPropagation();
            again();
          }}
        >
          <Icon name="refresh-cw" />
        </button>
      </p>
    {/if}
  </div>

  <div class="transport">
    <button
      class="icon-btn"
      type="button"
      aria-label={playing ? "一時停止" : "再生"}
      title={playing ? "一時停止" : "再生"}
      bind:this={starter}
      onclick={toggle}
    >
      <Icon name={playing ? "pause" : "play"} />
    </button>
    <div class="bar">
      <div class="parts" aria-hidden="true">
        {#each line?.parts ?? [] as part (part.id)}
          <span class="clip" style:flex-grow={part.seconds}></span>
        {/each}
      </div>
      <input
        type="range"
        min="0"
        max={line?.total ?? 1}
        step="any"
        value={time}
        disabled={!line}
        aria-label="再生位置"
        aria-valuetext={line ? spotText(line, time) : undefined}
        oninput={(event) => void show(event.currentTarget.valueAsNumber)}
      />
    </div>
    <span class="at">{clock(time)} / {clock(line?.total ?? 0)}</span>
  </div>

  <div class="onward">
    {#if blocked}
      <span class="note">{blocked}</span>
    {/if}
    <button
      class="btn primary"
      type="button"
      disabled={blocked !== null}
      onclick={onexport}
    >
      MP4 を書き出す
    </button>
  </div>
</div>

<style lang="sass">
  .player
    display: flex
    flex-direction: column
    min-width: 0
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface-raised)
    overflow: hidden

  // The top row: what closes the player, in its right corner, above the picture.
  .head
    display: flex
    justify-content: flex-end
    padding: var(--sp-1)

  // The frame of the joined video: the first video's. A video of another shape lies in its
  // middle, as large as fits, with black around it. --room is the most the stage is high.
  .stage
    position: relative
    align-self: center
    width: min(100%, calc(var(--room, 60dvh) * var(--w) / var(--h)))
    aspect-ratio: var(--w) / var(--h)
    background: #000
    cursor: pointer

    canvas
      display: block
      width: 100%
      height: 100%

    // the screens are drawn on the canvas, and do not show themselves
    video
      display: none

  .busy
    position: absolute
    inset: 0
    z-index: 2
    display: flex
    align-items: center
    justify-content: center
    background: var(--c-scrim)
    // a picture that is there at once is not covered: only a wait that lasts shows
    opacity: 0
    animation: wait 0s linear 300ms forwards

    .spinner
      margin: 0
      border-color: #fff
      border-right-color: transparent

  @keyframes wait
    to
      opacity: 1

  // Over the picture, so that the player is as high as it was.
  .problem
    position: absolute
    right: 0
    bottom: 0
    left: 0
    z-index: 3
    display: flex
    align-items: center
    gap: var(--sp-2)
    margin: 0
    padding: var(--sp-1) var(--sp-1) var(--sp-1) var(--sp-3)
    background: var(--c-scrim)
    color: #fff
    font-size: var(--fs-sm)
    cursor: default

    span
      flex: 1
      min-width: 0

    .icon-btn
      color: #fff

  .transport
    display: flex
    align-items: center
    gap: var(--sp-2)
    padding: var(--sp-1) var(--sp-3) 0 var(--sp-1)

  // The whole as a line: a block for each video, as long as the video, one right after the
  // other. The slider lies over it; its thumb is where the whole stands.
  .bar
    position: relative
    flex: 1 1 0
    min-width: 0
    height: 36px

  .parts
    position: absolute
    inset: 0 2px
    display: flex
    align-items: center

    span
      flex-basis: 0
      min-width: 0
      background: var(--c-muted)

    .clip
      height: 6px
      border-radius: 2px
      // a notch where a video ends and the next one follows
      box-shadow: inset -1px 0 0 var(--c-surface-raised)

  input
    position: absolute
    inset: 0
    width: 100%
    height: 100%
    margin: 0
    appearance: none
    background: transparent
    cursor: pointer

    &:disabled
      cursor: default

    &::-webkit-slider-runnable-track
      height: 100%
      background: transparent

    &::-webkit-slider-thumb
      appearance: none
      width: 6px
      height: 18px
      margin-top: 9px
      border-radius: 3px
      background: var(--c-accent)

    &::-moz-range-track
      height: 100%
      background: transparent

    &::-moz-range-thumb
      width: 6px
      height: 18px
      border: none
      border-radius: 3px
      background: var(--c-accent)

  .at
    flex-shrink: 0
    color: var(--c-muted)
    font-size: var(--fs-xs)
    font-variant-numeric: tabular-nums
    white-space: nowrap

  .onward
    display: flex
    flex-wrap: wrap
    align-items: center
    justify-content: flex-end
    gap: var(--sp-1) var(--sp-2)
    padding: var(--sp-2) var(--sp-3)
    border-top: 1px solid var(--c-border-subtle)

  .note
    min-width: 0
    color: var(--c-muted)
    font-size: var(--fs-xs)
    overflow-wrap: anywhere
</style>
