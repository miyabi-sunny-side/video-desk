import { expect, test } from "@playwright/test";

import { ONE_URL } from "../playwright.config";

// A desk whose settings name a single video model: there is nothing to choose.
test.use({ baseURL: ONE_URL });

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
