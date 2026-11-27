/**
 * Puts the focus back where it was lost: on the first of `places` that is on the page and
 * takes it. The focus is lost when it is on the body, as it is when what had it was taken
 * off the page, and when what has it is not shown any more (`visibility: hidden`), which the
 * browser lets go of a moment later. Where something has the focus, it keeps it: it was put
 * there on purpose.
 */
export function regain(...places: (HTMLElement | null | undefined)[]): void {
  const active = document.activeElement;
  if (
    active !== null &&
    active !== document.body &&
    getComputedStyle(active).visibility !== "hidden"
  ) {
    return;
  }
  for (const place of places) {
    if (place?.isConnected) {
      place.focus();
      if (document.activeElement === place) {
        return;
      }
    }
  }
}
