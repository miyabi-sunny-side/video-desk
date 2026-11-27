import {
  fetchHold,
  fetchLabels,
  fetchPhrases,
  holdQueue,
  resumeQueue,
  type Holding,
  type Info,
  type Label,
  type Phrase,
} from "./api";
import { currentLabel, loadLabel, saveLabel } from "./labels";

interface Shelf {
  labels: Label[] | null;
  current: string;
  /** What the server offers, once it said so. */
  info: Info | null;
  /** The label whose videos are played one after the other: the page shows that under its tab, and under no other. */
  preview: string | null;
  /** Where the queue stands, once it was read: whether anyone holds it. */
  hold: Holding | null;
  /** An open card of a video shows the last frames of its takes side by side in the place of its player, where two or more were made. The page keeps it until it is read anew. */
  lastFrames: boolean;
  /** The phrases of the label of the open tab, once they were read: those of no other label are kept. */
  phrases: { label: string; list: Phrase[] } | null;
}

/** What the page knows before it has read anything. */
function unread(): Shelf {
  return {
    labels: null,
    current: loadLabel(),
    info: null,
    preview: null,
    hold: null,
    lastFrames: false,
    phrases: null,
  };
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

/** Counts the changes the page made to the holds, begun and answered: a reading begun before one was answered shows what came before it, and is not shown. */
let holdChanges = 0;

/** Reads where the queue stands. */
export async function refreshHold(): Promise<void> {
  const at = holdChanges;
  const holding = await fetchHold();
  if (at === holdChanges) {
    shelf.hold = holding;
  }
}

/** Holds the queue, or while it is held, lifts every hold. */
export async function toggleHold(): Promise<void> {
  holdChanges += 1;
  try {
    shelf.hold = shelf.hold?.held ? await resumeQueue() : await holdQueue();
  } finally {
    holdChanges += 1;
  }
}

/** The phrases of the open tab's label, as they were read last: none until they are. */
export function phrasesHere(): Phrase[] {
  return shelf.phrases?.label === shelf.current ? shelf.phrases.list : [];
}

/** Keeps the phrases a request answered for `label`, while its tab is open. */
export function keepPhrases(label: string, list: Phrase[]): void {
  if (label === shelf.current) {
    shelf.phrases = { label, list };
  }
}

/** Reads the phrases of the open tab's label; those of the tab before go at once. */
export async function refreshPhrases(): Promise<void> {
  const label = shelf.current;
  if (shelf.phrases?.label !== label) {
    shelf.phrases = null;
  }
  keepPhrases(label, await fetchPhrases(label));
}
