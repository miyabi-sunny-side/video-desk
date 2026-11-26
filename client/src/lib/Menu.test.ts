import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";

import Menu, { type MenuEntry } from "./Menu.svelte";

/** Draws a menu of these entries; answers what each item and the menu's closing were told. */
function drawn(entries: (string | "---")[]) {
  const chosen: string[] = [];
  const onclose = vi.fn();
  const items: MenuEntry[] = entries.map((text) =>
    text === "---"
      ? { separator: true }
      : { text, onselect: () => chosen.push(text) },
  );
  render(Menu, { props: { label: "候補 2", x: 10, y: 20, items, onclose } });
  return { chosen, onclose };
}

const items = () => screen.getAllByRole("menuitem");

describe("a line between the items of a menu", () => {
  afterEach(cleanup);

  it("stands between the items it parts, and is no button", () => {
    drawn(["採用", "本採用", "---", "削除"]);
    expect(items().map((item) => item.textContent?.trim())).toEqual([
      "採用",
      "本採用",
      "削除",
    ]);
    const line = screen.getByRole("separator");
    expect(line.previousElementSibling).toBe(items()[1]);
    expect(line.nextElementSibling).toBe(items()[2]);
    expect(line.tagName).not.toBe("BUTTON");
    expect(line.hasAttribute("tabindex")).toBe(false);
  });

  it("is passed over by the arrows, Home and End", async () => {
    drawn(["採用", "本採用", "---", "削除"]);
    const [first, second, third] = items();
    second.focus();
    await fireEvent.keyDown(second, { key: "ArrowDown" });
    expect(document.activeElement).toBe(third);
    await fireEvent.keyDown(third, { key: "ArrowUp" });
    expect(document.activeElement).toBe(second);
    await fireEvent.keyDown(second, { key: "End" });
    expect(document.activeElement).toBe(third);
    await fireEvent.keyDown(third, { key: "Home" });
    expect(document.activeElement).toBe(first);
  });

  it("does nothing when it is pressed: the menu stays", async () => {
    const { chosen, onclose } = drawn(["採用", "本採用", "---", "削除"]);
    await fireEvent.click(screen.getByRole("separator"));
    expect(onclose).not.toHaveBeenCalled();
    expect(chosen).toEqual([]);
  });

  it("is not there in a menu without one, which goes round its items as before", async () => {
    const { chosen, onclose } = drawn(["動画をつなぐ", "名前を変える", "消す"]);
    expect(screen.queryByRole("separator")).toBeNull();
    const [first, , last] = items();
    last.focus();
    await fireEvent.keyDown(last, { key: "ArrowDown" });
    expect(document.activeElement).toBe(first);
    await fireEvent.click(items()[1]);
    expect(onclose).toHaveBeenCalledOnce();
    expect(chosen).toEqual(["名前を変える"]);
  });
});
