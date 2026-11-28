// What opens the menu of something on the page: a right click, a finger that rests on it, or
// the key for menus. One place for the label tabs and the takes of a card. And what the middle
// button of a mouse does, for the takes and the rows of the cards.

/** The middle button of a mouse (the wheel), as `MouseEvent.button` tells it. */
const MIDDLE = 1;

/**
 * Has `act` called when `node` is clicked with the middle button of the mouse (the wheel).
 * While that button is down on `node`, the page does not scroll by itself, as the browser
 * would have it.
 */
export function middleClick(node: HTMLElement, act: () => void) {
  let run = act;
  const onmousedown = (event: MouseEvent) => {
    if (event.button === MIDDLE) {
      event.preventDefault();
    }
  };
  const onauxclick = (event: MouseEvent) => {
    if (event.button === MIDDLE) {
      run();
    }
  };
  node.addEventListener("mousedown", onmousedown);
  node.addEventListener("auxclick", onauxclick);
  return {
    update(next: () => void) {
      run = next;
    },
    destroy() {
      node.removeEventListener("mousedown", onmousedown);
      node.removeEventListener("auxclick", onauxclick);
    },
  };
}

/** How long a finger rests on something before its menu opens. */
export const LONG_PRESS_MS = 500;
/** How far a resting finger may stray. */
export const LONG_PRESS_SLOP = 10;

/** Whether a key opens a menu: the menu key, or Shift+F10. */
export function opensMenu(key: string, shiftKey: boolean): boolean {
  return key === "ContextMenu" || (key === "F10" && shiftKey);
}

/** Whether a finger that came down at `from` and is at `to` now moved on: it scrolls, and does not rest. */
export function strayed(
  from: { x: number; y: number },
  to: { x: number; y: number },
): boolean {
  return Math.hypot(to.x - from.x, to.y - from.y) > LONG_PRESS_SLOP;
}

/**
 * Has `open` called with `node` when the menu of `node` is asked for: by a right click, by a finger (or a
 * pen) that rests on it for {@link LONG_PRESS_MS}, or by the key for menus while it has the
 * focus. The click that ends a press that opened the menu does nothing more: what a click on
 * `node` does is not done then.
 */
export function menuOpener(
  node: HTMLElement,
  open: (node: HTMLElement, at?: { x: number; y: number }) => void,
) {
  let ask = open;
  let press: { timer: number; x: number; y: number } | null = null;
  /** A press opened the menu: the click that ends it is not a click. */
  let pressed = false;

  function endPress() {
    if (press) {
      window.clearTimeout(press.timer);
      press = null;
    }
  }

  const oncontextmenu = (event: MouseEvent) => {
    event.preventDefault();
    ask(node, { x: event.clientX, y: event.clientY });
  };
  const onkeydown = (event: KeyboardEvent) => {
    if (opensMenu(event.key, event.shiftKey)) {
      event.preventDefault();
      ask(node);
    }
  };
  const onpointerdown = (event: PointerEvent) => {
    pressed = false;
    endPress();
    if (event.pointerType === "mouse") {
      return;
    }
    const point = { x: event.clientX, y: event.clientY };
    press = {
      ...point,
      timer: window.setTimeout(() => {
        press = null;
        pressed = true;
        ask(node, point);
      }, LONG_PRESS_MS),
    };
  };
  const onpointermove = (event: PointerEvent) => {
    if (press && strayed(press, { x: event.clientX, y: event.clientY })) {
      endPress();
    }
  };
  // before anything on the page hears of it
  const onclick = (event: MouseEvent) => {
    if (pressed) {
      pressed = false;
      event.preventDefault();
      event.stopImmediatePropagation();
    }
  };

  node.addEventListener("contextmenu", oncontextmenu);
  node.addEventListener("keydown", onkeydown);
  node.addEventListener("pointerdown", onpointerdown);
  node.addEventListener("pointermove", onpointermove);
  node.addEventListener("pointerup", endPress);
  node.addEventListener("pointercancel", endPress);
  node.addEventListener("click", onclick, { capture: true });
  return {
    update(next: (node: HTMLElement, at?: { x: number; y: number }) => void) {
      ask = next;
    },
    destroy() {
      endPress();
      node.removeEventListener("contextmenu", oncontextmenu);
      node.removeEventListener("keydown", onkeydown);
      node.removeEventListener("pointerdown", onpointerdown);
      node.removeEventListener("pointermove", onpointermove);
      node.removeEventListener("pointerup", endPress);
      node.removeEventListener("pointercancel", endPress);
      node.removeEventListener("click", onclick, { capture: true });
    },
  };
}
