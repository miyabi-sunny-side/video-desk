// The post-processing of a video: a still ordered of the frame on show, made by templates of
// its label in the order of its flow. Nothing here touches the page.
import type { Template } from "./api";

/** The rows of the flow on the window: each template chosen, in its order, and under them an empty row to choose the next one in, while fewer than `most` are chosen. */
export function rows(chosen: string[], most: number): (string | null)[] {
  return chosen.length < most ? [...chosen, null] : [...chosen];
}

/** `chosen` with row `at` set to template `id`: chosen in the empty row under the others, it is added after them, up to `most`. */
export function choose(
  chosen: string[],
  at: number,
  id: string,
  most: number,
): string[] {
  if (at < chosen.length) {
    return chosen.map((one, n) => (n === at ? id : one));
  }
  return chosen.length < most ? [...chosen, id] : [...chosen];
}

/** `chosen` without row `at`. */
export function unchoose(chosen: string[], at: number): string[] {
  return chosen.filter((_, n) => n !== at);
}

/** The templates of `chosen` that are among `templates`: one that was removed since drops out. */
export function present(chosen: string[], templates: Template[]): string[] {
  return chosen.filter((id) => templates.some((one) => one.id === id));
}

/** `takes` moved `by` (1 or -1), within 1 and `most`. */
export function stepped(takes: number, by: number, most: number): number {
  return Math.min(Math.max(takes + by, 1), most);
}

/** What a template is called among those to choose from: its name and its model's ("ベースのモデルがわからん"), and whether that is on offer. */
export function choiceName(one: Template): string {
  const gone = one.offered ? "" : "（今は選べないモデル）";
  return one.model === null
    ? `${one.name}${gone}`
    : `${one.name} — ${one.model}${gone}`;
}

/** Why the frame cannot be registered now, as its button says it: `null` when it can. */
export function unregistrable(
  chosen: string[],
  sending: boolean,
): string | null {
  if (chosen.length === 0) {
    return "調整テンプレートを選んでください";
  }
  return sending ? "送っています" : null;
}

/** The order of a still of `frame`, made by the templates `templates` in their order, in `takes` takes, under label `label`. */
export function templatesOrder(
  frame: File,
  templates: string[],
  takes: number,
  label: string,
): FormData {
  const form = new FormData();
  form.append("kind", "still");
  form.append("label", label);
  form.append("base", frame);
  for (const id of templates) {
    form.append("templates", id);
  }
  form.append("takes", String(takes));
  return form;
}
