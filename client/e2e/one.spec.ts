import { expect, test, type Locator } from "@playwright/test";

import { ONE_URL } from "../playwright.config";

// A desk whose settings name a single video model: there is nothing to choose.
test.use({ baseURL: ONE_URL });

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

  const before = await cards.getByRole("listitem").count();
  await card.getByRole("button", { name: "同じ内容でもう一度作る" }).click();
  await expect(cards.getByRole("listitem")).toHaveCount(before + 1);
  await expect(
    cards.getByRole("listitem").last().locator("video"),
  ).toBeVisible();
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
  // a frame becomes an end of the next video, and nothing else
  await unfold(card);
  await card.getByRole("button", { name: "コマを切り出す" }).click();
  const cut = card.getByRole("group", { name: "コマを切り出す" });
  await expect(
    cut.getByRole("button", { name: "最初の絵にする" }),
  ).toBeVisible();
  await expect(cut.getByRole("button", { name: "静止画にする" })).toHaveCount(
    0,
  );
  // what the page says before anything is ordered, for the count of what is shown at first
  if (process.env.SHOTS) {
    await page.screenshot({
      path: `${process.env.SHOTS}/one-form.png`,
      fullPage: true,
    });
  }
});
