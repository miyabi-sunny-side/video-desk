// What a page that stays open does when the server that answers it is of another version
// than the page: the server was updated in its place. Nothing here touches the page.

/** What the page does: nothing, read itself anew, or offer that to the user. */
export type Heard = "same" | "reload" | "offer";

/**
 * What a page built for version `page` does when the server answers as version `answered`.
 * A page that holds nothing of the user's (`quiet`: no words or pictures in the form, and no
 * window open) reads itself anew. One that does keeps them and offers it, and so does a page
 * that was read anew for that version already (`reloadedFor`): it is not read again and again.
 */
export function heard(
  answered: string,
  page: string,
  quiet: boolean,
  reloadedFor: string | null,
): Heard {
  if (answered === page) {
    return "same";
  }
  return quiet && reloadedFor !== answered ? "reload" : "offer";
}
