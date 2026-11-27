// @vitest-environment node
import { describe, expect, it } from "vitest";

import { heard } from "./stale";

describe("heard", () => {
  it("does nothing while the server is of the page's version", () => {
    expect(heard("0.1.20", "0.1.20", true, null)).toBe("same");
    expect(heard("0.1.20", "0.1.20", false, "0.1.21")).toBe("same");
  });

  it("reads the page anew for another version when it holds nothing of the user's", () => {
    expect(heard("0.1.21", "0.1.20", true, null)).toBe("reload");
    expect(heard("0.1.21", "0.1.20", true, "0.1.19")).toBe("reload");
  });

  it("offers it instead while the form or a window holds something", () => {
    expect(heard("0.1.21", "0.1.20", false, null)).toBe("offer");
  });

  it("does not read itself anew a second time for one version", () => {
    expect(heard("0.1.21", "0.1.20", true, "0.1.21")).toBe("offer");
  });
});
