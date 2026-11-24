import { fetchLabels, type Label } from "./api";
import { currentLabel, loadLabel, saveLabel } from "./labels";

/** The labels and the tab that is open, shared by the header and the page. */
export const shelf = $state<{ labels: Label[] | null; current: string }>({
  labels: null,
  current: loadLabel(),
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
