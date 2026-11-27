// The rows of the form of a still: one thing to do in each, with reference pictures of its
// own, made one after the other. The first row is the form's own words and reference
// pictures, which a video has as well; the rows after it are the still's steps. Nothing here
// touches the page.
import { moved } from "./order";
import type { Pick } from "./view";

/** A row of the form of a still after its first: one thing to do, with its reference pictures. */
export interface DraftStep {
  instruction: string;
  refs: Pick[];
}

/** A row of the form of a still: the first one, or a step after it. */
export type Row = DraftStep;

/** What a form holds of its rows. */
export interface Rows {
  instruction: string;
  refs: Pick[];
  steps: DraftStep[];
}

/** Every row of a form, the first among them. */
export function rowsOf(form: Rows): Row[] {
  return [{ instruction: form.instruction, refs: form.refs }, ...form.steps];
}

/** Whether a row says nothing and brings no picture. */
export function blank(row: Row): boolean {
  return row.instruction.trim() === "" && row.refs.length === 0;
}

/** The rows the form shows: the form's, and after them, while the last says something and a still takes `most` steps, an empty one where the next is written. */
export function shownRows(form: Rows, most: number): Row[] {
  const rows = rowsOf(form);
  const last = rows[rows.length - 1];
  const grows = last.instruction.trim() !== "" && rows.length < most;
  return grows ? [...rows, { instruction: "", refs: [] }] : rows;
}

/** The steps with no row in them that says nothing and brings no picture, but the last: an empty row is kept only at the end. */
export function tidied(steps: DraftStep[]): DraftStep[] {
  return steps.filter((step, n) => !blank(step) || n === steps.length - 1);
}

/** What the form holds once the row at `from` is put at `to`, with its reference pictures. */
export function reordered(form: Rows, from: number, to: number): Rows {
  const [first, ...steps] = moved(rowsOf(form), from, to);
  return { instruction: first.instruction, refs: first.refs, steps };
}

/** The row a picture that is sent to the reference pictures goes into: the last that says something, else the first. */
export function refRow(form: Rows): number {
  const rows = rowsOf(form);
  const written = rows.map((row) => row.instruction.trim() !== "");
  return Math.max(0, written.lastIndexOf(true));
}

/** The rows an order sends: those that say something or bring a picture; when none does, the first. */
export function sent(form: Rows): Row[] {
  const rows = rowsOf(form).filter((row) => !blank(row));
  return rows.length > 0 ? rows : rowsOf(form).slice(0, 1);
}

/** What the form holds once words are called up on row `row` (the empty one at the end, which the form only shows, among them), and the row they went into: that row while it says nothing, keeping its pictures, else a new row just below it, so that nothing written is lost. `null` when there is no room for one: the form holds as many rows as a still takes (`most`). */
export function called(
  form: Rows,
  row: number,
  words: string,
  most: number,
): { rows: Rows; at: number } | null {
  const rows = rowsOf(form).map((one) => ({ ...one }));
  if (row >= rows.length) {
    rows.push({ instruction: words, refs: [] });
  } else if (rows[row].instruction.trim() === "") {
    rows[row].instruction = words;
  } else if (rows.length >= most) {
    return null;
  } else {
    rows.splice(row + 1, 0, { instruction: words, refs: [] });
    row += 1;
  }
  const [first, ...steps] = rows;
  return {
    rows: { instruction: first.instruction, refs: first.refs, steps },
    at: Math.min(row, rows.length - 1),
  };
}
