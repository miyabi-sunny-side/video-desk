<script lang="ts">
  import { flushSync, tick } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";

  import type { Job } from "./api";
  import JobRow from "./JobRow.svelte";
  import Menu, { type MenuEntry } from "./Menu.svelte";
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
  import { dropsJob } from "./takes";
  import { usual } from "./view";
  import { canCopyStyleFrom, isArchived, isMilestone } from "./workbench";

  let {
    jobs,
    allJobs = jobs,
    videos,
    now,
    reordering = false,
    selectedId = null,
    playing = null,
    onselect,
    onfrom,
    onarrange,
    ondiscard,
    oncopystyle,
    onedit,
    onarchive,
    onmove,
    ondelete,
  }: {
    /** The visible jobs in the list (all, inbox, or archive), in label order. */
    jobs: Job[];
    /** Full list of jobs under the label, used to calculate usual generation durations. */
    allJobs?: Job[];
    /** The ids of the jobs an export joins, in the order it joins them. */
    videos: string[];
    /** The time, in seconds since the epoch. */
    now: number;
    /** Explicit reorder mode: shows left-edge drag grips only while true. */
    reordering?: boolean;
    /** The id of the job currently selected in the right-hand detail stage. */
    selectedId?: string | null;
    /** The id of the video on the stage where the videos are played one after the other. */
    playing?: string | null;
    /** Selects a job to inspect in the detail stage. */
    onselect: (job: Job) => void;
    /** Play the videos one after the other from a job's video on. Given while they are being played. */
    onfrom?: (job: Job) => void;
    /** The jobs were put in another order: their ids, first to last, and the one that was moved. */
    onarrange: (ids: string[], moved: string) => void;
    /** A job of one take is deleted at once, without a question (middle click or 1-take menu delete). */
    ondiscard: (job: Job) => void;
    /** Copies prompt, setting and reference pictures from `job` without clearing current start/end frames. */
    oncopystyle?: (job: Job) => void;
    /** Loads every field and picture of `job` back into the creation workbench. */
    onedit?: (job: Job) => void;
    /** Manually moves `job` into or out of the label's archive (`保管庫`). */
    onarchive?: (job: Job, archived: boolean) => void;
    /** Opens the move-label dialog for `job`. */
    onmove?: (job: Job) => void;
    /** Opens the delete confirmation modal for a multi-take job. */
    ondelete?: (job: Job) => void;
  } = $props();

  const SLOP = 4;
  const BETWEEN = 8;

  let grab: {
    id: string;
    pointer: number;
    y: number;
    dragging: boolean;
  } | null = null;
  let drag = $state<{ id: string; gap: number; mark: number | null } | null>(
    null,
  );
  let hold = $state<{ height: number; shift: number } | null>(null);
  let said = $state("");
  let lane = $state<HTMLElement | undefined>();
  let list = $state<HTMLElement | undefined>();
  let pointerY = 0;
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

  export function grasp(id: string) {
    const grip = list?.querySelector<HTMLElement>(`[data-grip="${id}"]`);
    grip?.closest("li")?.scrollIntoView({ block: "nearest" });
    grip?.focus({ preventScroll: true });
  }

  export function sorting(): boolean {
    return drag !== null;
  }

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

  function begin() {
    if (!grab || !lane || !list) {
      return;
    }
    grab.dragging = true;
    const header =
      document.querySelector("header")?.getBoundingClientRect().bottom ?? 0;
    const bar = document.querySelector(".shelf-bar");
    const barBottom =
      bar && getComputedStyle(bar).position === "sticky"
        ? bar.getBoundingClientRect().bottom
        : 0;
    headerBottom = Math.max(header, barBottom);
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

  function follow() {
    if (!grab?.dragging || !drag || !lane) {
      return;
    }
    let all = boxes();
    const from = place(drag.id);
    if (from < 0 || all.length === 0) {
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
      const above = all[gap - 1]?.bottom ?? all[gap].top - BETWEEN;
      const below = all[gap]?.top ?? above + BETWEEN;
      mark = (above + below) / 2 - lane.getBoundingClientRect().top;
    }
    if (drag.gap !== gap || drag.mark !== mark) {
      drag = { id: drag.id, gap, mark };
    }
    requestAnimationFrame(follow);
  }

  function end() {
    grab = null;
    drag = null;
    hold = null;
  }

  function onpointerdown(job: Job, event: PointerEvent) {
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

  let rowMenu = $state<{
    job: Job;
    x: number;
    y: number;
    anchor: HTMLElement;
  } | null>(null);

  function openRowMenu(
    job: Job,
    anchor: HTMLElement,
    at?: { x: number; y: number },
  ) {
    const rect = anchor.getBoundingClientRect();
    rowMenu = {
      job,
      x: at ? at.x : rect.left + 12,
      y: at ? at.y : rect.bottom,
      anchor,
    };
  }

  function closeRowMenu() {
    const back = rowMenu?.anchor;
    rowMenu = null;
    if (back?.isConnected) {
      back.focus();
    }
  }

  const rowMenuItems = $derived.by((): MenuEntry[] => {
    const job = rowMenu?.job;
    if (!job) {
      return [];
    }
    const copyable = canCopyStyleFrom(job);
    const items: MenuEntry[] = [];
    if (oncopystyle) {
      items.push({
        text: "プロンプトと設定画をコピー",
        disabled: !copyable,
        note: copyable ? undefined : "直接追加した画像です",
        onselect: () => oncopystyle(job),
      });
    }
    if (onedit) {
      items.push({
        text: "条件を丸ごと読み込む",
        disabled: !copyable || (job.templates?.length ?? 0) > 0,
        note: !copyable ? "直接追加した画像です" : undefined,
        onselect: () => onedit(job),
      });
    }
    if (onarchive && !isMilestone(job)) {
      const archived = isArchived(job);
      items.push({
        text: archived ? "作業場へ戻す" : "保管庫へ送る",
        onselect: () => onarchive(job, !archived),
      });
    }
    if (onmove) {
      items.push({
        text: "ラベルを移す",
        onselect: () => onmove(job),
      });
    }
    if (items.length > 0) {
      items.push({ separator: true });
    }
    items.push({
      text: "削除",
      danger: true,
      onselect: () => {
        if (dropsJob(job)) {
          ondiscard(job);
        } else if (ondelete) {
          ondelete(job);
        } else {
          ondiscard(job);
        }
      },
    });
    return items;
  });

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
      <JobRow
        {job}
        {now}
        usual={(made) => usual(allJobs, job, made)}
        number={number > 0 ? number : null}
        grip={gripOf(job)}
        {reordering}
        fixed={jobs.length < 2}
        held={drag?.id === job.id}
        selected={selectedId === job.id}
        playing={playing === job.id}
        onselect={() => onselect(job)}
        onfrom={onfrom ? () => onfrom(job) : undefined}
        ondiscard={() => ondiscard(job)}
        onmenu={(anchor, at) => openRowMenu(job, anchor, at)}
      />
    {/each}
  </ul>
  {#if drag && drag.mark !== null}
    <div class="mark" style:top={`${drag.mark}px`} aria-hidden="true"></div>
  {/if}
  {#if rowMenu}
    <Menu
      label="仕事の操作"
      items={rowMenuItems}
      x={rowMenu.x}
      y={rowMenu.y}
      onclose={closeRowMenu}
    />
  {/if}
</div>
<p class="said" role="status">{said}</p>

<style lang="sass">
  .lane
    position: relative

  .jobs
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    margin: 0
    padding: 0
    list-style: none

  .sorting
    user-select: none

  .mark
    position: absolute
    left: 0
    right: 0
    height: 2px
    margin-top: -1px
    border-radius: var(--radius-full)
    background: var(--c-accent)
    pointer-events: none

  .said
    position: absolute
    width: 1px
    height: 1px
    margin: 0
    overflow: hidden
    clip-path: inset(50%)
    white-space: nowrap
</style>
