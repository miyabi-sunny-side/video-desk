import type { Locator } from "@playwright/test";

import { ONE_PORT, ONE_ROOT } from "../playwright.config";
import { expect, test as base } from "./fixtures";
import { halt, serve } from "./rig";

// A desk whose settings name a single video model: there is nothing to choose. The worker
// starts it before the first of its tests of this file.
const test = base.extend<object, { one: void }>({
  one: [
    async ({}, use) => {
      const desk = await serve(ONE_ROOT, ONE_PORT, { one: true });
      await use();
      await halt(desk, ONE_ROOT, ONE_PORT);
    },
    { scope: "worker", auto: true },
  ],
});
test.use({ baseURL: `http://127.0.0.1:${ONE_PORT}` });

/** Opens a card with its row: every card begins folded. */
async function unfold(card: Locator) {
  const row = card.locator(":scope > .toggle");
  await row.click();
  await expect(row).toHaveAttribute("aria-expanded", "true");
}

test("a desk with one model offers no choice, and makes its videos with that one", async ({
  page,
}) => {
  await page.goto("/");
  const words = page.getByRole("textbox", { name: "どんな動画にするか" });
  await expect(words).toBeVisible();
  await expect(page.getByRole("combobox", { name: "モデル" })).toHaveCount(0);
  await expect(page.locator("form select")).toHaveCount(0);

  await words.fill("猫が振り向く");
  await page.getByRole("button", { name: "作る", exact: true }).click();
  const cards = page.getByRole("list", { name: "作った動画" });
  const card = cards.getByRole("listitem").last();
  await expect(card.locator("video")).toBeVisible();
  await unfold(card);
  await card.getByText("詳しく").click();
  await expect(card.locator(".made")).toHaveText(
    /^seed \d+・unet（8 step・euler・simple）$/,
  );

  // another take of the job, made with that model as well
  const before = await cards.getByRole("listitem").count();
  await card.getByRole("button", { name: "同じ内容でもう一度作る" }).click();
  await expect(
    card.getByRole("radio", { name: /^候補 2・出来た/ }),
  ).toHaveCount(1);
  await expect(cards.getByRole("listitem")).toHaveCount(before);
  await expect(card.locator(".made")).toHaveText(
    /^unet（8 step・euler・simple）$/,
  );
});

test("a desk without image models offers no still", async ({ page }) => {
  await page.goto("/");
  const words = page.getByRole("textbox", { name: "どんな動画にするか" });
  await expect(words).toBeVisible();
  await expect(page.getByRole("group", { name: "作る物" })).toHaveCount(0);
  await expect(page.getByRole("radio", { name: "静止画" })).toHaveCount(0);
  await expect(page.getByRole("group", { name: "長さ" })).toBeVisible();

  await words.fill("猫があくびをする");
  await page.getByRole("button", { name: "作る", exact: true }).click();
  // the card of this order, among those the other tests left
  const card = page
    .getByRole("list", { name: "作った動画" })
    .getByRole("listitem")
    .filter({ hasText: "猫があくびをする" });
  await expect(card.locator("video")).toBeVisible();
  // a frame becomes a picture of the next video, and nothing else
  await unfold(card);
  await card.getByRole("button", { name: "コマを切り出す" }).click();
  const cut = card.getByRole("group", { name: "コマを切り出す" });
  await expect(cut.locator(".ends").getByRole("button")).toHaveText([
    "開始画",
    "終了画",
    "設定画",
  ]);
  // what the page says before anything is ordered, for the count of what is shown at first
  if (process.env.SHOTS) {
    await page.screenshot({
      path: `${process.env.SHOTS}/one-form.png`,
      fullPage: true,
    });
  }
});
