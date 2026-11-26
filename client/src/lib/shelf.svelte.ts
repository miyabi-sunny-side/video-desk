import { fetchLabels, type Info, type Label } from "./api";
import { currentLabel, loadLabel, saveLabel } from "./labels";

interface Shelf {
  labels: Label[] | null;
  current: string;
  /** What the server offers, once it said so. */
  info: Info | null;
  /** The label whose videos are played one after the other: the page shows that under its tab, and under no other. */
  preview: string | null;
}

/** What the page knows before it has read anything. */
function unread(): Shelf {
  return { labels: null, current: loadLabel(), info: null, preview: null };
}

/** The labels and the tab that is open, shared by the header and the page. */
export const shelf = $state<Shelf>(unread());

/** Forgets what was read, as a page that is read anew does: for a test, which reads the page anew in one document. */
export function forget(): void {
  Object.assign(shelf, unread());
}

/** Opens a tab, and remembers it for the next visit. */
export function select(id: string): void {
  shelf.current = id;
  saveLabel(id);
}

/** Reads the labels again. A tab whose label is gone gives way to the default label. */
export async function refreshLabels(): Promise<void> {
  const labels = await fetchLabels();
  shelf.labels = labels;
  const current = currentLabel(labels, shelf.current);
  if (current !== shelf.current) {
    select(current);
  }
}

/** Has a label's videos played one after the other, as an export would join them. Its tab opens. */
export function askPreview(id: string): void {
  select(id);
  shelf.preview = id;
}
