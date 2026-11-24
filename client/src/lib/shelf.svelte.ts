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
}>({
  labels: null,
  current: loadLabel(),
  info: null,
  asked: null,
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

/** Asks for a label's videos to be written to the depot. Its tab opens: the page shows there how it goes. */
export function askExport(id: string): void {
  select(id);
  shelf.asked = id;
}
