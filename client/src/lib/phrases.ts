// The phrases a label keeps for its stills: instructions that are called up on a row of the
// form instead of being written again. Nothing here touches the page.
import { Refused, type Phrase } from "./api";

/** How many characters of its words a phrase without a name is called by. */
export const PHRASE_HEAD = 24;

/** What a phrase is called in a menu: its name, else the head of its words, on one line. */
export function phraseName(phrase: Phrase): string {
  if (phrase.name !== "") {
    return phrase.name;
  }
  const line = phrase.text.split(/\s+/).join(" ");
  const head = [...line];
  return head.length > PHRASE_HEAD
    ? `${head.slice(0, PHRASE_HEAD).join("")}…`
    : line;
}

/** Whether `words` are those of one of `phrases`, as the desk compares them: without the space around them. */
export function registered(phrases: Phrase[], words: string): boolean {
  const text = words.trim();
  return phrases.some((phrase) => phrase.text === text);
}

/** Why a change to the phrases was not made, as the page tells it. */
export function phraseProblem(error: unknown): string {
  if (!(error instanceof Refused)) {
    return "できませんでした。もう一度試してください";
  }
  const told: Record<string, string> = {
    phrase_taken: "同じ文の頻出命令が在ります",
    text_empty: "文を書いてください",
    text_too_long: "文が長すぎます",
    name_too_long: "呼び名が長すぎます",
    phrases_full: "これ以上登録できません",
    no_such_phrase: "その頻出命令はもう在りません",
    no_such_label: "このラベルはもう在りません",
  };
  return told[error.error] ?? error.message;
}
