import { DEFAULT_LABEL } from "./labels";
import { isClientRoute, matchRoute, type AppRoute } from "./routes";

function initialRoute(): { route: AppRoute; path: string } {
  if (typeof window === "undefined") {
    return {
      route: { kind: "label", label: DEFAULT_LABEL, view: null },
      path: "/",
    };
  }
  const { pathname, search } = window.location;
  return {
    route: matchRoute(pathname, search),
    path: pathname + search,
  };
}

const current = $state<{ route: AppRoute; path: string }>(initialRoute());

export const router = {
  get route(): AppRoute {
    return current.route;
  },
  get path(): string {
    return current.path;
  },
};

export function syncRoute(): void {
  const { pathname, search } = window.location;
  current.route = matchRoute(pathname, search);
  current.path = pathname + search;
}

export function navigate(path: string, opts?: { replace?: boolean }): void {
  const url = new URL(path, window.location.origin);
  const next = url.pathname + url.search;
  if (window.location.pathname + window.location.search === next) {
    syncRoute();
    return;
  }
  if (opts?.replace) {
    window.history.replaceState(null, "", next);
  } else {
    window.history.pushState(null, "", next);
  }
  syncRoute();
}

function onDocumentClick(event: MouseEvent): void {
  if (event.defaultPrevented || event.button !== 0) {
    return;
  }
  if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) {
    return;
  }
  const target = event.target as Element | null;
  const anchor = target?.closest<HTMLAnchorElement>("a[href]");
  if (
    !anchor ||
    anchor.target === "_blank" ||
    anchor.hasAttribute("download")
  ) {
    return;
  }
  const href = anchor.getAttribute("href");
  if (!href || !href.startsWith("/") || !isClientRoute(anchor.pathname)) {
    return;
  }
  event.preventDefault();
  navigate(href);
}

export function initRouter(): () => void {
  syncRoute();
  window.addEventListener("popstate", syncRoute);
  document.addEventListener("click", onDocumentClick);
  return () => {
    window.removeEventListener("popstate", syncRoute);
    document.removeEventListener("click", onDocumentClick);
  };
}
