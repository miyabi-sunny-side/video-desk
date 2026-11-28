import { DEFAULT_LABEL } from "./labels";
import type { ListView } from "./workbench";

export type AppRoute =
  | { kind: "label"; label: string; view: ListView | null }
  | { kind: "job"; label: string; job: string; view: ListView | null }
  | { kind: "preview"; label: string; view: ListView | null };

const VIEWS: readonly ListView[] = ["storyboard", "inbox", "all", "archive"];

const LABEL_JOB_PATTERN = /^\/labels\/([^/]+)\/jobs\/([^/]+)$/;
const LABEL_PREVIEW_PATTERN = /^\/labels\/([^/]+)\/preview$/;
const LABEL_PATTERN = /^\/labels\/([^/]+)$/;

const CLIENT_ROUTES: readonly RegExp[] = [
  /^\/$/,
  LABEL_PATTERN,
  LABEL_JOB_PATTERN,
  LABEL_PREVIEW_PATTERN,
];

function safeDecode(segment: string): string {
  try {
    return decodeURIComponent(segment);
  } catch {
    return segment;
  }
}

export function parseView(search: string): ListView | null {
  const value = new URLSearchParams(search).get("view");
  return value && (VIEWS as readonly string[]).includes(value)
    ? (value as ListView)
    : null;
}

export function matchRoute(pathname: string, search = ""): AppRoute {
  const view = parseView(search);
  const jobMatch = pathname.match(LABEL_JOB_PATTERN);
  if (jobMatch) {
    return {
      kind: "job",
      label: safeDecode(jobMatch[1]),
      job: safeDecode(jobMatch[2]),
      view,
    };
  }
  const previewMatch = pathname.match(LABEL_PREVIEW_PATTERN);
  if (previewMatch) {
    return {
      kind: "preview",
      label: safeDecode(previewMatch[1]),
      view,
    };
  }
  const labelMatch = pathname.match(LABEL_PATTERN);
  if (labelMatch) {
    return {
      kind: "label",
      label: safeDecode(labelMatch[1]),
      view,
    };
  }
  return { kind: "label", label: DEFAULT_LABEL, view };
}

/** Whether the SPA renders `pathname` itself; other paths, such as `/api/`, belong to the server. */
export function isClientRoute(pathname: string): boolean {
  return CLIENT_ROUTES.some((pattern) => pattern.test(pathname));
}

export function routePath(route: AppRoute): string {
  const query = route.view ? `?view=${route.view}` : "";
  const labelSeg = encodeURIComponent(route.label);
  if (route.kind === "job") {
    return `/labels/${labelSeg}/jobs/${encodeURIComponent(route.job)}${query}`;
  }
  if (route.kind === "preview") {
    return `/labels/${labelSeg}/preview${query}`;
  }
  if (route.label === DEFAULT_LABEL) {
    return `/${query}`;
  }
  return `/labels/${labelSeg}${query}`;
}
