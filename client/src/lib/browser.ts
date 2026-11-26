// What the page asks of the browser itself, in one place: a test without a browser (jsdom
// cannot read a page anew) puts its own in its place.
export const browser = {
  /** Reads the page anew, as the browser's reload does. */
  reload(): void {
    location.reload();
  },
};
