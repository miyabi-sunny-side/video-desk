// Putting the rows of a list in another order: the arithmetic of a drag and of the arrow
// keys, and what the marks on a row are called. Nothing here touches the page.

/** Where a row lies on screen. */
export interface Box {
  top: number;
  bottom: number;
}

/** `list` with the item at `from` put at `to`. A place outside the list changes nothing. */
export function moved<T>(list: readonly T[], from: number, to: number): T[] {
  const next = [...list];
  const inside = (place: number) =>
    Number.isInteger(place) && place >= 0 && place < list.length;
  if (inside(from) && inside(to)) {
    next.splice(to, 0, ...next.splice(from, 1));
  }
  return next;
}

/** The gap a pointer at height `y` points at: gap `n` lies before row `n`, the last one after the last row. */
export function gapAt(boxes: readonly Box[], y: number): number {
  const below = boxes.findIndex((box) => y < (box.top + box.bottom) / 2);
  return below < 0 ? boxes.length : below;
}

/** Where the row at `from` ends up when it is dropped into `gap`; `null` when that leaves it where it is. */
export function landing(from: number, gap: number): number | null {
  if (gap === from || gap === from + 1) {
    return null;
  }
  return gap < from ? gap : gap - 1;
}

/** Where one press of an arrow key takes the row at `from`; `null` beyond the ends. */
export function stepped(
  from: number,
  by: -1 | 1,
  length: number,
): number | null {
  const to = from + by;
  return to < 0 || to >= length ? null : to;
}

/** How near an edge the pointer has to be for the page to scroll under a drag. */
const EDGE = 72;
/** The most the page scrolls in one frame. */
const FASTEST = 24;

/** The room that is kept between the first or the last row and the edge: the line that shows the gap lies there. */
const ROOM = 16;

/**
 * How far the page scrolls in a frame while a row is dragged at height `y`: up (negative)
 * near the top of `view`, what is in sight of the page, down near its bottom, faster the
 * nearer. `rows` is where the rows lie, from the first to the last: the page scrolls no
 * further than they reach, so they are never scrolled out of sight.
 */
export function edgeScroll(y: number, view: Box, rows: Box): number {
  const speed = (depth: number) =>
    Math.ceil((Math.min(depth, EDGE) / EDGE) * FASTEST);
  if (y < view.top + EDGE) {
    const hidden = Math.max(0, view.top + ROOM - rows.top);
    const by = Math.min(speed(view.top + EDGE - y), hidden);
    return by === 0 ? 0 : -by;
  }
  if (y > view.bottom - EDGE) {
    const hidden = Math.max(0, rows.bottom - (view.bottom - ROOM));
    return Math.min(speed(y - (view.bottom - EDGE)), hidden);
  }
  return 0;
}

/**
 * How far down the short rows are pushed inside their list while one is dragged, so that
 * the `middle` of the held row comes under the `pointer`. `room` is what the list, which
 * keeps the height it had, has left below the rows: they are not pushed beyond it.
 */
export function rowShift(
  pointer: number,
  middle: number,
  room: number,
): number {
  return Math.max(0, Math.min(pointer - middle, room));
}

/** What the grip of a row is called. `number`: which of the joined videos the row is, from 1. */
export function gripName(number: number | null): string {
  return number === null
    ? "順番を入れ替える"
    : `${number} 本目。順番を入れ替える`;
}

/** What is said once a row was moved to `place` (from 0) among `total`. */
export function movedText(place: number, total: number): string {
  return `${place + 1} 番目へ移しました（全 ${total} 件）`;
}

/** What the mark at the end of a row is called: it switches the pause of `seconds` the joined video makes after the row's video. */
export function pauseName(seconds: number): string {
  return `この動画の後で ${seconds} 秒止める`;
}

/** What the joined video does after a row's video, as the mark stands. */
export function pauseHint(on: boolean, seconds: number): string {
  return on
    ? `つないだ動画は、この動画の後で ${seconds} 秒止まります`
    : "つないだ動画は、この動画の後で止まりません";
}
