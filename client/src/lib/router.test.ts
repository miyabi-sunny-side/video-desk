import { waitFor } from "@testing-library/svelte";
import { afterEach, describe, expect, it } from "vitest";

import { DEFAULT_LABEL } from "./labels";
import { initRouter, navigate, router } from "./router.svelte";
import { isClientRoute, matchRoute, routePath } from "./routes";

describe("routes", () => {
  it("maps /, /labels/:label, /labels/:label/jobs/:job, and /labels/:label/preview", () => {
    expect(matchRoute("/")).toEqual({
      kind: "label",
      label: DEFAULT_LABEL,
      view: null,
    });
    expect(matchRoute("/", "?view=all")).toEqual({
      kind: "label",
      label: DEFAULT_LABEL,
      view: "all",
    });
    expect(matchRoute("/labels/course")).toEqual({
      kind: "label",
      label: "course",
      view: null,
    });
    expect(matchRoute("/labels/course/jobs/j-123", "?view=archive")).toEqual({
      kind: "job",
      label: "course",
      job: "j-123",
      view: "archive",
    });
    expect(matchRoute("/labels/course/preview")).toEqual({
      kind: "preview",
      label: "course",
      view: null,
    });
  });

  it("ignores unknown view queries and normalizes unknown paths to default label", () => {
    expect(matchRoute("/labels/course", "?view=bogus")).toEqual({
      kind: "label",
      label: "course",
      view: null,
    });
    expect(matchRoute("/no/such/page")).toEqual({
      kind: "label",
      label: DEFAULT_LABEL,
      view: null,
    });
  });

  it("decodes and encodes path segments safely", () => {
    const route = {
      kind: "job" as const,
      label: "my label/1",
      job: "job#2",
      view: "inbox" as const,
    };
    const path = routePath(route);
    expect(path).toBe("/labels/my%20label%2F1/jobs/job%232?view=inbox");
    const [pathname, search = ""] = path.split("?");
    expect(matchRoute(pathname, `?${search}`)).toEqual(route);
  });

  it("builds clean root path for default label and explicit paths for others", () => {
    expect(routePath({ kind: "label", label: DEFAULT_LABEL, view: null })).toBe(
      "/",
    );
    expect(
      routePath({ kind: "label", label: DEFAULT_LABEL, view: "all" }),
    ).toBe("/?view=all");
    expect(routePath({ kind: "label", label: "lbl-1", view: null })).toBe(
      "/labels/lbl-1",
    );
    expect(
      routePath({ kind: "preview", label: DEFAULT_LABEL, view: null }),
    ).toBe("/labels/default/preview");
  });

  it("distinguishes client routes from server paths", () => {
    expect(isClientRoute("/")).toBe(true);
    expect(isClientRoute("/labels/lbl-1")).toBe(true);
    expect(isClientRoute("/labels/lbl-1/jobs/j1")).toBe(true);
    expect(isClientRoute("/labels/lbl-1/preview")).toBe(true);
    expect(isClientRoute("/api/jobs/j1/takes/1/still")).toBe(false);
    expect(isClientRoute("/healthz")).toBe(false);
    expect(isClientRoute("/unknown")).toBe(false);
  });
});

describe("router", () => {
  afterEach(() => {
    window.history.replaceState(null, "", "/");
  });

  it("navigate() pushes history and updates the route state", () => {
    const teardown = initRouter();

    navigate("/labels/course/jobs/j1?view=all");

    expect(window.location.pathname).toBe("/labels/course/jobs/j1");
    expect(window.location.search).toBe("?view=all");
    expect(router.route).toEqual({
      kind: "job",
      label: "course",
      job: "j1",
      view: "all",
    });
    teardown();
  });

  it("navigate() with replace updates URL without stacking duplicate history", () => {
    const teardown = initRouter();
    const before = window.history.length;

    navigate("/?view=all", { replace: true });

    expect(window.history.length).toBe(before);
    expect(router.route).toEqual({
      kind: "label",
      label: DEFAULT_LABEL,
      view: "all",
    });
    teardown();
  });

  it("the browser back button returns to the previous route", async () => {
    const teardown = initRouter();
    window.history.replaceState(null, "", "/");
    navigate("/labels/course/jobs/j1");

    window.history.back();

    await waitFor(() =>
      expect(router.route).toEqual({
        kind: "label",
        label: DEFAULT_LABEL,
        view: null,
      }),
    );
    expect(window.location.pathname).toBe("/");
    teardown();
  });

  it("intercepts clicks on internal client links", () => {
    const teardown = initRouter();
    const anchor = document.createElement("a");
    anchor.href = "/labels/course";
    anchor.textContent = "course";
    document.body.appendChild(anchor);

    anchor.click();

    expect(window.location.pathname).toBe("/labels/course");
    expect(router.route).toEqual({
      kind: "label",
      label: "course",
      view: null,
    });
    anchor.remove();
    teardown();
  });

  function clickOutcome(anchor: HTMLAnchorElement): boolean {
    let prevented = false;
    const record = (event: Event) => {
      prevented = event.defaultPrevented;
      event.preventDefault();
    };
    window.addEventListener("click", record);
    document.body.appendChild(anchor);
    anchor.click();
    anchor.remove();
    window.removeEventListener("click", record);
    return prevented;
  }

  it("leaves download links and server /api/ links to the browser", () => {
    const teardown = initRouter();

    const dl = document.createElement("a");
    dl.href = "/labels/course";
    dl.download = "";
    expect(clickOutcome(dl)).toBe(false);
    expect(window.location.pathname).toBe("/");

    const api = document.createElement("a");
    api.href = "/api/jobs/j1/takes/1/still";
    expect(clickOutcome(api)).toBe(false);
    expect(window.location.pathname).toBe("/");

    teardown();
  });
});
