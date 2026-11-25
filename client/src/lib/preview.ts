// Playing the videos of a label one after the other, as an export would join them: which
// video shows at which moment of the whole. Nothing here touches the page or a video.
import type { Job, Label } from "./api";
import { NO_VIDEOS } from "./export";
import { takeFile } from "./takes";
import { clock } from "./view";

/** A video's part of the whole: it plays from `start` for `seconds`, and the next one follows at once. */
export interface Part {
  id: string;
  start: number;
  seconds: number;
}

/** The whole: every video's part in the order they play, and how long all of it lasts. */
export interface Timeline {
  parts: Part[];
  total: number;
}

/** A moment of the whole: `at` seconds into the video at `index`. */
export interface Spot {
  index: number;
  at: number;
}

/**
 * The ids of the videos an export joins, in the order it joins them, as far as the page
 * holds their jobs. `videos` is that order as the server tells it; `jobs` the jobs of the
 * label.
 */
export function sequence(
  jobs: readonly Job[],
  videos: readonly string[],
): string[] {
  const known = new Set(jobs.map((job) => job.id));
  return videos.filter((id) => known.has(id));
}

/**
 * Where the video each job uses is served, by the job's id: the file of the take it uses,
 * not the job's own address, so that a take chosen since is another file to the browser,
 * and not one it holds already. A job that has none made is left out.
 */
export function sources(jobs: readonly Job[]): Record<string, string> {
  return Object.fromEntries(
    jobs.flatMap((job) =>
      job.using === null ? [] : [[job.id, takeFile(job, job.using)]],
    ),
  );
}

/**
 * Where each video lies in the whole: each one right after the one before it. `lengths` is
 * how long each video is, in seconds, by its id. `null` until every length is known, and
 * without a video.
 */
export function timeline(
  videos: readonly string[],
  lengths: Readonly<Record<string, number>>,
): Timeline | null {
  const parts: Part[] = [];
  let start = 0;
  for (const id of videos) {
    const seconds = lengths[id];
    if (seconds === undefined) {
      return null;
    }
    parts.push({ id, start, seconds });
    start += seconds;
  }
  return parts.length > 0 ? { parts, total: start } : null;
}

/**
 * What shows at `time` seconds of the whole. A time outside it is taken as its nearest end.
 * The video is the last one that has begun by then: where a video begins is told by its
 * `start` alone, not by the lengths before it, whose sum may fall short of it by a hair.
 */
export function spotAt(line: Timeline, time: number): Spot {
  const last = line.parts.length - 1;
  if (time >= line.total) {
    return { index: last, at: line.parts[last].seconds };
  }
  const after = line.parts.findIndex((part) => part.start > time);
  const index = after < 0 ? last : Math.max(after - 1, 0);
  const part = line.parts[index];
  return {
    index,
    at: Math.min(Math.max(0, time - part.start), part.seconds),
  };
}

/** Whether nothing of the whole is left to play: the stage shows the last video, played to its end (`over`). */
export function finished(
  line: Timeline,
  index: number,
  over: boolean,
): boolean {
  return over && index >= line.parts.length - 1;
}

/** The moment of the whole that lies `into` seconds into the video at `index`. */
export function timeOf(line: Timeline, index: number, into: number): number {
  const part = line.parts[index];
  return part.start + Math.min(Math.max(into, 0), part.seconds);
}

/** Where the video after the one at `index` begins (`by` 1), or the one before it (-1): the ends of the whole beyond the last and the first. */
export function neighbour(line: Timeline, index: number, by: -1 | 1): number {
  const to = index + by;
  if (to >= line.parts.length) {
    return line.total;
  }
  return line.parts[Math.max(to, 0)].start;
}

/** The size of a frame, or of a picture, in pixels. */
export interface Size {
  width: number;
  height: number;
}

/**
 * Where a picture lies in the frame of the joined video: as large as fits, in the middle.
 * The rest of the frame is black, as in the joined video.
 */
export function fitted(
  frame: Size,
  picture: Size,
): { x: number; y: number; width: number; height: number } {
  const scale = Math.min(
    frame.width / picture.width,
    frame.height / picture.height,
  );
  const width = picture.width * scale;
  const height = picture.height * scale;
  return {
    x: (frame.width - width) / 2,
    y: (frame.height - height) / 2,
    width,
    height,
  };
}

/**
 * How much of the window the stage takes from the list, in px: its height where it stays
 * in sight (`sticky`) above the list, nothing where it lies beside the list or scrolls
 * away with the page. What is brought into sight in the list is brought below that.
 */
export function taken(
  stage: { left: number; right: number; height: number },
  list: { left: number; right: number },
  sticky: boolean,
): number {
  const above = stage.left < list.right && list.left < stage.right;
  return sticky && above ? stage.height : 0;
}

/** Where the whole stands at `time`, in words: the time, the length, and the video that shows. */
export function spotText(line: Timeline, time: number): string {
  const spot = spotAt(line, time);
  return `${clock(time)} / ${clock(line.total)}、${spot.index + 1} 本目`;
}

/** Why the videos of a label cannot be played one after the other; `null` when they can. */
export function previewBlock(label: Label): string | null {
  return label.videos > 0 ? null : NO_VIDEOS;
}

/** A key pressed on the page, as far as closing the stage goes. */
export interface Pressed {
  key: string;
  altKey: boolean;
  ctrlKey: boolean;
  metaKey: boolean;
  isComposing: boolean;
  defaultPrevented: boolean;
}

/**
 * Whether a key pressed anywhere on the page closes the stage: Escape, wherever the focus
 * is. Not while a window or a menu is over the page, or a card is dragged (`layered`):
 * that one gives way first. Not when what has the focus took the key already, or the key
 * gives up a conversion of the input method.
 */
export function closesStage(pressed: Pressed, layered: boolean): boolean {
  return (
    pressed.key === "Escape" &&
    !pressed.altKey &&
    !pressed.ctrlKey &&
    !pressed.metaKey &&
    !pressed.isComposing &&
    !pressed.defaultPrevented &&
    !layered
  );
}
