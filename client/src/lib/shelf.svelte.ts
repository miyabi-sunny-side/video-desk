import { fetchLabels, type Info, type Label } from "./api";
import { currentLabel, loadLabel, saveLabel } from "./labels";

/** The labels and the tab that is open, shared by the header and the page. */
export const shelf = $state<{
  labels: Label[] | null;
  current: string;
  /** What the server offers, once it said so. */
  info: Info | null;
  /** The label whose videos were asked to be written to the depot, until the page takes it up. */
  asked: string | null;
  /** The label whose videos are played one after the other: the page shows that under its tab, and under no other. */
  preview: string | null;
}>({
  labels: null,
  current: loadLabel(),
  info: null,
  asked: null,
  preview: null,
});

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

/** Asks for a label's videos to be written to the depot. Its tab opens: the page shows there how it goes. */
export function askExport(id: string): void {
  select(id);
  shelf.asked = id;
}
