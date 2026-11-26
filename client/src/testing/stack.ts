// Which of two elements a browser paints in front, from the DOM and the computed styles alone
// (CSS 2.2 appendix E, and the top layer): no element has a place or a size in jsdom.
//
// What it leaves out: floats and inline content, which it counts as blocks; and `@media`
// rules, which jsdom does not apply (their styles are not among the computed ones).

/** The elements in the top layer, in the order they were shown: the last is in front. */
const shown: Element[] = [];

/** Has `showPopover` and `hidePopover` put an element in the top layer and take it out, as a browser does: jsdom has neither. */
export function installTopLayer(): void {
  shown.length = 0;
  HTMLElement.prototype.showPopover = function (this: HTMLElement) {
    hide(this);
    shown.push(this);
  };
  HTMLElement.prototype.hidePopover = function (this: HTMLElement) {
    hide(this);
  };
}

function hide(element: Element) {
  const at = shown.indexOf(element);
  if (at >= 0) {
    shown.splice(at, 1);
  }
}

/** Whether `element` is in the top layer itself. */
export function onTop(element: Element): boolean {
  return shown.includes(element);
}

/** The element of the top layer that holds `element`, or `null`. */
function topOf(element: Element): Element | null {
  for (let at: Element | null = element; at; at = at.parentElement) {
    if (onTop(at)) {
      return at;
    }
  }
  return null;
}

/** The z-index of an element, where it counts: `null` for auto. */
function zIndex(element: Element, style: CSSStyleDeclaration): number | null {
  if (style.zIndex === "" || style.zIndex === "auto") {
    return null;
  }
  const parent = element.parentElement;
  const display = parent ? getComputedStyle(parent).display : "";
  // it counts on a positioned box, and on an item of a flex or grid container
  return positioned(style) || /(^|-)(flex|grid)$/.test(display)
    ? Number(style.zIndex)
    : null;
}

function positioned(style: CSSStyleDeclaration): boolean {
  return style.position !== "" && style.position !== "static";
}

/** Whether `element` makes a stacking context of its own. */
function context(element: Element): boolean {
  const style = getComputedStyle(element);
  return (
    element === document.documentElement ||
    onTop(element) ||
    style.position === "fixed" ||
    style.position === "sticky" ||
    zIndex(element, style) !== null ||
    (style.opacity !== "" && Number(style.opacity) < 1) ||
    (style.transform !== "" && style.transform !== "none") ||
    (style.filter !== "" && style.filter !== "none") ||
    style.isolation === "isolate"
  );
}

/** The stacking contexts that hold `element`, from the outermost in: the top layer's element, or the root, is the first. With `element` itself when it makes one. */
function contexts(element: Element): Element[] {
  const found: Element[] = [];
  const top = topOf(element);
  for (let at: Element | null = element; at; at = at.parentElement) {
    if (context(at)) {
      found.unshift(at);
    }
    if (at === top) {
      break;
    }
  }
  return found;
}

/** Where `one`, a part of stacking context `within`, is painted there: by layer (the context's own box, a negative z-index, what is not positioned, what is positioned without a z-index or with 0, a positive z-index) and then by z-index. */
function rank(one: Element, within: Element): [number, number] {
  if (one === within) {
    // its own background, under all it holds
    return [-1, 0];
  }
  if (context(one)) {
    const z = zIndex(one, getComputedStyle(one)) ?? 0;
    return [z < 0 ? 0 : z === 0 ? 2 : 3, z];
  }
  return positioned(getComputedStyle(one)) ? [2, 0] : [1, 0];
}

/** What `element` is painted as in stacking context `within`: the stacking context in it that holds the element, else the nearest positioned box around it (which paints what is not positioned within it), else the element itself. */
function part(element: Element, within: Element): Element {
  const held = contexts(element);
  const inner = held[held.indexOf(within) + 1];
  if (inner && inner !== within) {
    return inner;
  }
  for (
    let at: Element | null = element;
    at && at !== within;
    at = at.parentElement
  ) {
    if (positioned(getComputedStyle(at))) {
      return at;
    }
  }
  return element;
}

/** Whether `a` comes later than `b` in the order of the document (a child after its parent). */
function later(a: Element, b: Element): boolean {
  return Boolean(
    b.compareDocumentPosition(a) & Node.DOCUMENT_POSITION_FOLLOWING,
  );
}

/** Whether `a` is painted in front of `b` where the two overlap. */
export function inFront(a: Element, b: Element): boolean {
  const [topA, topB] = [topOf(a), topOf(b)];
  if (topA !== topB) {
    // the top layer is in front of the page; of two of its elements, the one shown last
    return (
      topB === null ||
      (topA !== null && shown.indexOf(topA) > shown.indexOf(topB))
    );
  }
  const [ofA, ofB] = [contexts(a), contexts(b)];
  let common = 0;
  while (
    common + 1 < ofA.length &&
    common + 1 < ofB.length &&
    ofA[common + 1] === ofB[common + 1]
  ) {
    common += 1;
  }
  const within = ofA[common];
  const [partA, partB] = [part(a, within), part(b, within)];
  if (partA !== partB) {
    const [rankA, rankB] = [rank(partA, within), rank(partB, within)];
    if (rankA[0] !== rankB[0] || rankA[1] !== rankB[1]) {
      return (
        rankA[0] > rankB[0] || (rankA[0] === rankB[0] && rankA[1] > rankB[1])
      );
    }
    return later(partA, partB);
  }
  return later(a, b);
}
