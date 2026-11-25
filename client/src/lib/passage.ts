/** A stretch of a text: from `start` up to, and without, `end`. */
export interface Span {
  start: number;
  end: number;
}

/** What begins a line of a list, and the time a line of the timeline stands for. */
const MARK = /^\s*(?:[-*•・]\s+)?/;
const TIME = /^\[[^\]\n]*\]\s*/;
/** The name a line of a list gives what follows it, one word: "Camera: ". */
const NAME = /^[A-Za-z_][\w-]{0,30}:(?:\s+|$)/;
/** A line that only announces what follows: "Timeline:". */
const HEADING = /^[^.!?。！？]*[:：]\s*$/;

const OPENING = "「『“";
const CLOSING = "」』”";

/** `span` without the space at its ends; `null` when nothing is left. */
function trimmed(text: string, span: Span): Span | null {
  let { start, end } = span;
  while (start < end && /\s/.test(text[start])) {
    start += 1;
  }
  while (end > start && /\s/.test(text[end - 1])) {
    end -= 1;
  }
  return start < end ? { start, end } : null;
}

/** The sentences of `text` between `from` and `to`: a mark inside quotes, or a point inside a number, ends none. */
function sentences(text: string, from: number, to: number): Span[] {
  const found: Span[] = [];
  let start = from;
  let depth = 0;
  let quoted = false;
  const close = (end: number) => {
    const sentence = trimmed(text, { start, end });
    if (sentence) {
      found.push(sentence);
    }
    start = end;
  };
  for (let at = from; at < to; at += 1) {
    const letter = text[at];
    if (letter === '"') {
      quoted = !quoted;
    } else if (OPENING.includes(letter)) {
      depth += 1;
    } else if (CLOSING.includes(letter)) {
      depth = Math.max(0, depth - 1);
    } else if (!quoted && depth === 0) {
      const next = at + 1 < to ? text[at + 1] : " ";
      if (
        "。！？".includes(letter) ||
        (".!?".includes(letter) && /\s/.test(next))
      ) {
        close(at + 1);
      }
    }
  }
  close(to);
  return found;
}

/**
 * The passage of `text` a translation is asked for: what is selected between `start` and
 * `end`, or, with nothing selected, the sentence the caret stands in. On a line of the
 * timeline that is the whole step, without its time. `null` where there is nothing to
 * translate: on an empty line, and on a line that is a heading.
 */
export function passageAt(
  text: string,
  start: number,
  end: number,
): Span | null {
  const within = (at: number) => Math.min(Math.max(at, 0), text.length);
  const [from, to] = [
    within(Math.min(start, end)),
    within(Math.max(start, end)),
  ];
  if (from !== to) {
    return trimmed(text, { start: from, end: to });
  }
  const lineStart = text.lastIndexOf("\n", from - 1) + 1;
  const newline = text.indexOf("\n", from);
  const lineEnd = newline < 0 ? text.length : newline;
  let body =
    lineStart + (MARK.exec(text.slice(lineStart, lineEnd))?.[0].length ?? 0);
  const time = TIME.exec(text.slice(body, lineEnd));
  if (time) {
    return trimmed(text, { start: body + time[0].length, end: lineEnd });
  }
  if (body > lineStart) {
    body += NAME.exec(text.slice(body, lineEnd))?.[0].length ?? 0;
  }
  if (HEADING.test(text.slice(body, lineEnd))) {
    return null;
  }
  const found = sentences(text, body, lineEnd);
  return found.find((sentence) => from <= sentence.end) ?? found.at(-1) ?? null;
}

/** `text` with `replacement` in the place of `span`, and where the replacement stands in it. */
export function replaceSpan(
  text: string,
  span: Span,
  replacement: string,
): { text: string; span: Span } {
  return {
    text: text.slice(0, span.start) + replacement + text.slice(span.end),
    span: { start: span.start, end: span.start + replacement.length },
  };
}
