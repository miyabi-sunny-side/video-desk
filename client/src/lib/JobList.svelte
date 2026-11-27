<script lang="ts">
  import { flushSync, tick } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";

  import type { Info, Job, Kind } from "./api";
  import JobCard from "./JobCard.svelte";
  import {
    edgeScroll,
    gapAt,
    landing,
    moved,
    movedText,
    rowShift,
    stepped,
    type Box,
  } from "./order";
  import { usual, type Place } from "./view";

  let {
    jobs,
    videos,
    info,
    now,
    playing = null,
    ordering,
    onfrom,
    onarrange,
    onframe,
    onuse,
    onagain,
    onwith,
    onedit,
    oncancel,
    ondelete,
    ondiscard,
    onforget,
    onsettle,
    onchoose,
    onretake,
    onmove,
    onfollow,
    onprocess,
  }: {
    /** The jobs of the open tab, in the order of its label: the first is joined first. */
    jobs: Job[];
    /** The ids of the jobs an export joins, in the order it joins them. */
    videos: string[];
    /** What the desk offers: the frames per second of the videos, and the models a take can be added with. */
    info: Info;
    /** The time, in seconds since the epoch. */
    now: number;
    /** The id of the video on the stage where the videos are played one after the other. */
    playing?: string | null;
    /** Play the videos one after the other from a job's video on. Given while they are being played. */
    onfrom?: (job: Job) => void;
    /** The jobs were put in another order: their ids, first to last, and the one that was moved. */
    onarrange: (ids: string[], moved: string) => void;
    /** What the form orders: what a picture of a job can be sent to follows it. */
    ordering: Kind;
    /** A frame cut out of a job's video is sent to a place of the form. */
    onframe: (job: Job, to: Place, file: File) => void;
    /** The still take `n` of a job made is sent to a place of the form. */
    onuse: (job: Job, to: Place, n: number) => void;
    /** The job gets another take: of the model named, or of its own (`null`). */
    onagain: (job: Job, model: string | null) => void;
    /** The job gets a take of each of the models named. */
    onwith: (job: Job, models: string[]) => void;
    /** A job's words are put back into the form. */
    onedit: (job: Job) => void;
    /** Every take of a job that is not over is stopped. */
    oncancel: (job: Job) => void;
    /** A job is to be deleted, with every take of it: asked first. */
    ondelete: (job: Job) => void;
    /** A job of one take is deleted at once, without a question. */
    ondiscard: (job: Job) => void;
    /** Take `n` of a job is deleted at once. */
    onforget: (job: Job, n: number) => void;
    /** Take `n` of a job is to be settled on, and every other take deleted: asked first. */
    onsettle: (job: Job, n: number) => void;
    /** Take `n` is adopted: it becomes the job's video for now. */
    onchoose: (job: Job, n: number) => void;
    /** Take `n` is made again: the job gets another take with its seed. */
    onretake: (job: Job, n: number) => void;
    onmove: (job: Job) => void;
    /** The last frame of a job's video was cut out, to begin a video that goes on from it. */
    onfollow: (job: Job, file: File) => void;
    /** A still that changes the last frame of a job's video with phrases, one step each, is ordered: answers why it was not taken, or `null`. Given where the desk makes stills. */
    onprocess?: (
      job: Job,
      frame: File,
      texts: string[],
    ) => Promise<string | null>;
  } = $props();

  /** How far the pointer goes before a press on a grip is a drag. */
  const SLOP = 4;
  /** The space between two rows, as the style sheet below sets it. */
  const BETWEEN = 12;

  /** A grip that is pressed, and whether the press has become a drag. */
  let grab: {
    id: string;
    pointer: number;
    y: number;
    dragging: boolean;
  } | null = null;
  /** The row that is dragged, the gap it would be dropped into, and where the line that shows the gap lies. */
  let drag = $state<{ id: string; gap: number; mark: number | null } | null>(
    null,
  );
  /** While a row is dragged the rows are short: the list keeps the height it had, and the rows lie where the pointer is. */
  let hold = $state<{ height: number; shift: number } | null>(null);
  /** What a screen reader is told after a move. */
  let said = $state("");
  let lane = $state<HTMLElement | undefined>();
  let list = $state<HTMLElement | undefined>();
  /** Where the pointer was last seen. */
  let pointerY = 0;
  /** The bottom of the header: the page scrolls under a drag near it. */
  let headerBottom = 0;

  function rows(): HTMLElement[] {
    return Array.from(list?.querySelectorAll<HTMLElement>(":scope > li") ?? []);
  }

  function boxes(): Box[] {
    return rows().map((row) => row.getBoundingClientRect());
  }

  function place(id: string): number {
    return jobs.findIndex((job) => job.id === id);
  }

  /** Brings a job into sight and puts the focus on its grip: where the keyboard goes on from. */
  export function grasp(id: string) {
    const grip = list?.querySelector<HTMLElement>(`[data-grip="${id}"]`);
    grip?.closest("li")?.scrollIntoView({ block: "nearest" });
    grip?.focus({ preventScroll: true });
  }

  /** Whether a row is being dragged: the page is not moved under it. */
  export function sorting(): boolean {
    return drag !== null;
  }

  /** Tells the page of the new order, and keeps the moved row in sight and its grip in hand. */
  async function settle(id: string, from: number, to: number) {
    onarrange(
      moved(
        jobs.map((job) => job.id),
        from,
        to,
      ),
      id,
    );
    said = movedText(to, jobs.length);
    await tick();
    grasp(id);
  }

  /** The press has become a drag: the rows become short, and stay under the pointer. */
  function begin() {
    if (!grab || !lane || !list) {
      return;
    }
    grab.dragging = true;
    headerBottom =
      document.querySelector("header")?.getBoundingClientRect().bottom ?? 0;
    hold = { height: lane.getBoundingClientRect().height, shift: 0 };
    drag = { id: grab.id, gap: place(grab.id), mark: null };
    flushSync();
    const row = rows()[place(grab.id)]?.getBoundingClientRect();
    if (row) {
      const room = hold.height - list.getBoundingClientRect().height;
      const shift = rowShift(pointerY, (row.top + row.bottom) / 2, room);
      hold = { height: hold.height, shift };
      flushSync();
    }
    requestAnimationFrame(follow);
  }

  /** Every frame of a drag: the page scrolls near its edges, and the gap under the pointer is found. */
  function follow() {
    if (!grab?.dragging || !drag || !lane) {
      return;
    }
    let all = boxes();
    const from = place(drag.id);
    if (from < 0 || all.length === 0) {
      // the job went while it was dragged
      end();
      return;
    }
    const by = edgeScroll(
      pointerY,
      { top: headerBottom, bottom: window.innerHeight },
      { top: all[0].top, bottom: all[all.length - 1].bottom },
    );
    if (by !== 0) {
      window.scrollBy(0, by);
      all = boxes();
    }
    const gap = gapAt(all, pointerY);
    let mark: number | null = null;
    if (landing(from, gap) !== null) {
      // between the two rows, or half the space between rows beyond the first and the last
      const above = all[gap - 1]?.bottom ?? all[gap].top - BETWEEN;
      const below = all[gap]?.top ?? above + BETWEEN;
      mark = (above + below) / 2 - lane.getBoundingClientRect().top;
    }
    if (drag.gap !== gap || drag.mark !== mark) {
      drag = { id: drag.id, gap, mark };
    }
    requestAnimationFrame(follow);
  }

  /** The drag is over: the rows are as tall as they were. */
  function end() {
    grab = null;
    drag = null;
    hold = null;
  }

  function onpointerdown(job: Job, event: PointerEvent) {
    // a press that never ended, as when its grip went from the page, gives way to a new one
    if (event.button !== 0 || grab?.dragging) {
      return;
    }
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    pointerY = event.clientY;
    grab = {
      id: job.id,
      pointer: event.pointerId,
      y: event.clientY,
      dragging: false,
    };
  }

  function onpointermove(event: PointerEvent) {
    if (event.pointerId !== grab?.pointer) {
      return;
    }
    pointerY = event.clientY;
    if (!grab.dragging && Math.abs(pointerY - grab.y) >= SLOP) {
      begin();
    }
  }

  function onpointerup(event: PointerEvent) {
    if (event.pointerId !== grab?.pointer) {
      return;
    }
    const { id } = grab;
    const from = place(id);
    const to = drag && from >= 0 ? landing(from, drag.gap) : null;
    end();
    if (to !== null) {
      void settle(id, from, to);
    }
  }

  /** The press is over without a drop: the pointer was taken away. */
  function onpointercancel(event: PointerEvent) {
    if (event.pointerId === grab?.pointer) {
      end();
    }
  }

  function onkeydown(job: Job, event: KeyboardEvent) {
    if (event.key !== "ArrowUp" && event.key !== "ArrowDown") {
      return;
    }
    event.preventDefault();
    const from = place(job.id);
    const to = grab
      ? null
      : stepped(from, event.key === "ArrowUp" ? -1 : 1, jobs.length);
    if (to !== null) {
      void settle(job.id, from, to);
    }
  }

  function onescape(event: KeyboardEvent) {
    if (event.key === "Escape" && grab?.dragging) {
      event.preventDefault();
      end();
    }
  }

  function gripOf(job: Job): HTMLButtonAttributes {
    return {
      onpointerdown: (event) => onpointerdown(job, event),
      onpointermove,
      onpointerup,
      onpointercancel,
      onlostpointercapture: onpointercancel,
      onkeydown: (event) => onkeydown(job, event),
    };
  }
</script>

<svelte:window onkeydown={onescape} />

<div
  class="lane"
  bind:this={lane}
  style:min-height={hold ? `${hold.height}px` : undefined}
  style:padding-top={hold ? `${hold.shift}px` : undefined}
>
  <ul
    class="jobs"
    class:sorting={drag !== null}
    aria-label="作った動画"
    bind:this={list}
  >
    {#each jobs as job (job.id)}
      {@const number = videos.indexOf(job.id) + 1}
      <JobCard
        {job}
        {info}
        {now}
        fps={info.fps}
        usual={(made) => usual(jobs, job, made)}
        number={number > 0 ? number : null}
        grip={gripOf(job)}
        fixed={jobs.length < 2}
        held={drag?.id === job.id}
        small={drag !== null}
        playing={playing === job.id}
        {ordering}
        onfrom={onfrom ? () => onfrom(job) : undefined}
        onframe={(to, file) => onframe(job, to, file)}
        onuse={(to, n) => onuse(job, to, n)}
        onagain={(model) => onagain(job, model)}
        onwith={(models) => onwith(job, models)}
        onedit={() => onedit(job)}
        oncancel={() => oncancel(job)}
        ondelete={() => ondelete(job)}
        ondiscard={() => ondiscard(job)}
        onforget={(n) => onforget(job, n)}
        onsettle={(n) => onsettle(job, n)}
        onchoose={(n) => onchoose(job, n)}
        onretake={(n) => onretake(job, n)}
        onmove={() => onmove(job)}
        onfollow={(file) => onfollow(job, file)}
        onprocess={onprocess &&
          ((frame, texts) => onprocess(job, frame, texts))}
      />
    {/each}
  </ul>
  {#if drag && drag.mark !== null}
    <div class="mark" style:top={`${drag.mark}px`} aria-hidden="true"></div>
  {/if}
</div>
<p class="said" role="status">{said}</p>

<style lang="sass">
  .lane
    position: relative

  .jobs
    display: flex
    flex-direction: column
    gap: var(--sp-3)
    margin: 0
    padding: 0
    list-style: none

  // A drag does not mark the words it passes over.
  .sorting
    user-select: none

  // Where the dragged row would go.
  .mark
    position: absolute
    left: 0
    right: 0
    height: 2px
    margin-top: -1px
    border-radius: var(--radius-full)
    background: var(--c-accent)
    pointer-events: none

  // Said to a screen reader, not shown.
  .said
    position: absolute
    width: 1px
    height: 1px
    margin: 0
    overflow: hidden
    clip-path: inset(50%)
    white-space: nowrap
</style>
