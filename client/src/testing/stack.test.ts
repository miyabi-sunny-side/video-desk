import { afterEach, describe, expect, it } from "vitest";

import { inFront } from "./stack";

/** Lays out `html` with `css` alone and answers the elements by their ids. */
function lay(css: string, html: string): Record<string, HTMLElement> {
  document.head
    .querySelectorAll("style[data-laid]")
    .forEach((one) => one.remove());
  const style = document.createElement("style");
  style.dataset.laid = "";
  style.textContent = css;
  document.head.append(style);
  document.body.innerHTML = html;
  return Object.fromEntries(
    [...document.body.querySelectorAll<HTMLElement>("[id]")].map((one) => [
      one.id,
      one,
    ]),
  );
}

afterEach(() => {
  document.head
    .querySelectorAll("style[data-laid]")
    .forEach((one) => one.remove());
  document.body.innerHTML = "";
});

describe("which of two elements is painted in front", () => {
  it("the higher z-index, whatever the order of the document", () => {
    const { low, high } = lay(
      "#low { position: relative; z-index: 2 } #high { position: absolute; z-index: 3 }",
      '<div id="high"></div><div id="low"></div>',
    );
    expect(inFront(high, low)).toBe(true);
    expect(inFront(low, high)).toBe(false);
  });

  it("of two with the same z-index, the later in the document", () => {
    const { first, second } = lay(
      "div { position: relative; z-index: 1 }",
      '<div id="first"></div><div id="second"></div>',
    );
    expect(inFront(second, first)).toBe(true);
    expect(inFront(first, second)).toBe(false);
  });

  it("a positioned element before one that is not, though it comes first", () => {
    const { lifted, flat } = lay(
      "#lifted { position: relative }",
      '<div id="lifted"></div><div id="flat"></div>',
    );
    expect(inFront(lifted, flat)).toBe(true);
    expect(inFront(flat, lifted)).toBe(false);
  });

  it("a negative z-index behind what is not positioned", () => {
    const { under, flat } = lay(
      "#under { position: relative; z-index: -1 }",
      '<div id="flat"></div><div id="under"></div>',
    );
    expect(inFront(flat, under)).toBe(true);
  });

  it("a child is held in the stacking context of its parent: its own z-index counts within it", () => {
    const { child, other } = lay(
      "#parent { position: relative; z-index: 1 } #child { position: relative; z-index: 100 } #other { position: relative; z-index: 2 }",
      '<div id="parent"><div id="child"></div></div><div id="other"></div>',
    );
    expect(inFront(other, child)).toBe(true);
    expect(inFront(child, other)).toBe(false);
  });

  it("a positioned parent without a z-index makes no stacking context: its child's z-index counts outside it", () => {
    const { child, other } = lay(
      "#parent { position: relative } #child { position: relative; z-index: 5 } #other { position: relative; z-index: 1 }",
      '<div id="parent"><div id="child"></div></div><div id="other"></div>',
    );
    expect(inFront(child, other)).toBe(true);
  });

  it("what is not positioned within a positioned parent is painted with that parent", () => {
    const { inside, other } = lay(
      "#parent { position: relative } #other { position: relative }",
      '<div id="parent"><p id="inside"></p></div><div id="other"></div>',
    );
    expect(inFront(other, inside)).toBe(true);
    expect(inFront(inside, other)).toBe(false);
  });

  it("fixed, sticky, a lower opacity, a transform, a filter and isolation each hold their children", () => {
    for (const holds of [
      "position: fixed",
      "position: sticky",
      "opacity: 0.5",
      "transform: translateX(1px)",
      "filter: blur(1px)",
      "isolation: isolate",
    ]) {
      const { child, other } = lay(
        `#parent { ${holds} } #child { position: relative; z-index: 100 } #other { position: relative; z-index: 1 }`,
        '<div id="parent"><div id="child"></div></div><div id="other"></div>',
      );
      expect(inFront(other, child), holds).toBe(true);
    }
  });

  it("the z-index of a grid item counts though it is not positioned", () => {
    const { item, other } = lay(
      "#grid { display: grid } #item { z-index: 3 } #other { position: relative; z-index: 2 }",
      '<div id="grid"><div id="item"></div></div><div id="other"></div>',
    );
    expect(inFront(item, other)).toBe(true);
  });

  it("an element in front of its parent, and what is within it in front of the rest of the page", () => {
    const { parent, child, other } = lay(
      "#parent { position: relative; z-index: 2 } #other { position: relative; z-index: 1 }",
      '<div id="parent"><span id="child"></span></div><div id="other"></div>',
    );
    expect(inFront(child, parent)).toBe(true);
    expect(inFront(child, other)).toBe(true);
  });
});

describe("the top layer", () => {
  it("what is shown as a popover, and what is within it, is in front of the whole page", () => {
    const { layer, inside, high } = lay(
      "#high { position: fixed; z-index: 9999 }",
      '<div id="layer"><p id="inside"></p></div><div id="high"></div>',
    );
    layer.showPopover();
    expect(inFront(layer, high)).toBe(true);
    expect(inFront(inside, high)).toBe(true);
    expect(inFront(high, inside)).toBe(false);
    layer.hidePopover();
    expect(inFront(inside, high)).toBe(false);
  });

  it("of two popovers, the one shown last", () => {
    const { one, two } = lay("", '<div id="two"></div><div id="one"></div>');
    two.showPopover();
    one.showPopover();
    expect(inFront(one, two)).toBe(true);
    expect(inFront(two, one)).toBe(false);
  });
});
