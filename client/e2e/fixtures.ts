// The test of the page tests: it opens the desk of its worker (baseURL), and its page looks
// again at what it waits for as many times as often as the desk does (TEMPO). The page's
// code is not changed: the intervals it sets are shortened as it sets them. A test that
// installs Playwright's clock has the clock's intervals instead, as long as the page sets
// them.
import { test as base } from "@playwright/test";

import { PORT, TEMPO } from "../playwright.config";

export const test = base.extend({
  baseURL: `http://127.0.0.1:${PORT}`,
  page: async ({ page }, use) => {
    await page.addInitScript((tempo) => {
      const set = window.setInterval.bind(window);
      window.setInterval = ((
        handler: TimerHandler,
        timeout?: number,
        ...rest: unknown[]
      ) =>
        set(
          handler,
          (timeout ?? 0) / tempo,
          ...rest,
        )) as typeof window.setInterval;
    }, TEMPO);
    await use(page);
  },
});

export { expect } from "@playwright/test";
