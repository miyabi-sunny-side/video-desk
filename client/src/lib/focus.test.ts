import { afterEach, describe, expect, it } from "vitest";

import { regain } from "./focus";

function button(name: string, on = true): HTMLButtonElement {
  const made = document.createElement("button");
  made.textContent = name;
  if (on) {
    document.body.append(made);
  }
  return made;
}

describe("regain", () => {
  afterEach(() => {
    document.body.replaceChildren();
  });

  it("puts the focus that went with what was taken off the page on the first place that is on it", () => {
    const gone = button("gone");
    const here = button("here");
    gone.focus();
    gone.remove();

    regain(gone, here);

    expect(document.activeElement).toBe(here);
  });

  it("passes over a place that is not on the page, or cannot take the focus", () => {
    const off = button("off", false);
    const disabled = button("disabled");
    disabled.disabled = true;
    const here = button("here");

    regain(off, disabled, null, undefined, here);

    expect(document.activeElement).toBe(here);
  });

  it("leaves the focus where something has it", () => {
    const put = button("put");
    const here = button("here");
    put.focus();

    regain(here);

    expect(document.activeElement).toBe(put);
  });

  it("takes the focus from what is not shown any more, though it still has it", () => {
    const hidden = button("hidden");
    const here = button("here");
    hidden.focus();
    hidden.style.visibility = "hidden";

    regain(here);

    expect(document.activeElement).toBe(here);
  });

  it("leaves the focus lost where there is no place to put it", () => {
    const gone = button("gone");
    gone.focus();
    gone.remove();

    regain(gone, null);

    expect(document.activeElement).toBe(document.body);
  });
});
