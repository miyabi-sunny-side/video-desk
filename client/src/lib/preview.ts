// Playing the videos of a label one after the other, as an export would join them: which
// video shows at which moment of the whole, and where the whole stands still. Nothing here
// touches the page or a video.
import type { Job, Label } from "./api";
import { NO_VIDEOS } from "./export";
import { clock } from "./view";

/** One of the videos that are played: a finished job, and whether the joined video pauses after it. */
export interface Clip {
  id: string;
  pause: boolean;
}

/** A video's part of the whole: it plays from `start` for `seconds`, then its last picture stands for `still` seconds (0 without a pause). */
export interface Part {
  id: string;
  start: number;
  seconds: number;
  still: number;
}

/** The whole: every video's part in the order they play, and how long all of it lasts. */
export interface Timeline {
  parts: Part[];
  total: number;
}

/** A moment of the whole: `at` seconds into the video at `index`, or on its last picture while its pause lasts (`still`). */
export interface Spot {
  index: number;
  at: number;
  still: boolean;
}

/**
 * The videos an export joins, in the order it joins them, with their pauses as the page
 * shows them. `videos` is that order as the server tells it; `jobs` the jobs of the label.
 */
export function sequence(
  jobs: readonly Job[],
  videos: readonly string[],
): Clip[] {
  const known = new Map(jobs.map((job) => [job.id, job]));
  return videos.flatMap((id) => {
    const job = known.get(id);
    return job ? [{ id, pause: job.pause }] : [];
  });
}

/**
 * Where each video lies in the whole. `lengths` is how long each video is, in seconds, by
 * its id, and `pause` how long a pause lasts. `null` until every length is known, and
 * without a video.
 */
export function timeline(
  clips: readonly Clip[],
  lengths: Readonly<Record<string, number>>,
  pause: number,
): Timeline | null {
  const parts: Part[] = [];
  let start = 0;
  for (const clip of clips) {
    const seconds = lengths[clip.id];
    if (seconds === undefined) {
      return null;
    }
    const still = clip.pause ? pause : 0;
    parts.push({ id: clip.id, start, seconds, still });
    start += seconds + still;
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
    const part = line.parts[last];
    return { index: last, at: part.seconds, still: part.still > 0 };
  }
  const after = line.parts.findIndex((part) => part.start > time);
  const index = after < 0 ? last : Math.max(after - 1, 0);
  const part = line.parts[index];
  const into = Math.max(0, time - part.start);
  return into < part.seconds
    ? { index, at: into, still: false }
    : { index, at: part.seconds, still: part.still > 0 };
}

/**
 * Whether nothing of the whole is left to play: the stage shows the last video, played to
 * its end (`over`), and the pause after it is over too. `still`: the stage stands on the
 * last picture for a pause, and has for `stood` seconds.
 */
export function finished(
  line: Timeline,
  index: number,
  over: boolean,
  still: boolean,
  stood: number,
): boolean {
  const part = line.parts[index];
  if (index < line.parts.length - 1) {
    return false;
  }
  return still ? stood >= part.still : over && part.still === 0;
}

/** The moment of the whole that lies `into` seconds into the part of the video at `index`, its pause counted on. */
export function timeOf(line: Timeline, index: number, into: number): number {
  const part = line.parts[index];
  return part.start + Math.min(Math.max(into, 0), part.seconds + part.still);
}

/** Where the video after the one at `index` begins (`by` 1), or the one before it (-1): the ends of the whole beyond the last and the first. */
export function neighbour(line: Timeline, index: number, by: -1 | 1): number {
  const to = index + by;
  if (to >= line.parts.length) {
    return line.total;
  }
  return line.parts[Math.max(to, 0)].start;
}

/** A moment inside the last picture of a video of `seconds` at `fps` pictures a second: a video that is brought there shows that picture. */
export function lastPicture(seconds: number, fps: number): number {
  return Math.max(0, seconds - 1 / (2 * fps));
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
  const standing = spot.still ? "の後で静止" : "";
  return `${clock(time)} / ${clock(line.total)}、${spot.index + 1} 本目${standing}`;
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
