import { Refused, type DeskFinal, type Label } from "./api";

/**
 * Where the pictures are chosen from: the local asset library (under the open label, under
 * another label, or the whole of it), or image-desk (its finished pictures, or its characters).
 */
export type Stock = "same" | "other" | "all" | "finals" | "characters";

/** The tabs of the window that chooses pictures: those of the library where reference pictures go (none for one picture), then image-desk's where it is configured: its finished pictures, and its characters where reference pictures go. */
export function stockTabs(
  refs: boolean,
  imageDesk: boolean,
): { id: Stock; name: string }[] {
  const library: { id: Stock; name: string }[] = refs
    ? [
        { id: "same", name: "同ラベル" },
        { id: "other", name: "別ラベル" },
        { id: "all", name: "すべて" },
      ]
    : [{ id: "all", name: "素材" }];
  if (!imageDesk) {
    return refs ? library : [];
  }
  return [
    ...library,
    { id: "finals", name: "完成画像" },
    ...(refs ? [{ id: "characters" as const, name: "キャラクター" }] : []),
  ];
}

/** Every label besides the currently open one. */
export function otherLabels(labels: Label[], current: string): Label[] {
  return labels.filter((label) => label.id !== current);
}

/** The query of `GET /api/assets` for a stock; `null` while there is nothing to list from the library. */
export function assetsQuery(
  stock: Stock,
  current: string,
  other: string | null,
): string | null {
  if (stock === "finals" || stock === "characters") {
    return null;
  }
  const listed = stock === "same" ? current : stock === "other" ? other : "";
  if (listed === null) {
    return null;
  }
  if (listed === "") {
    return "";
  }
  return `?${new URLSearchParams({ label: listed }).toString()}`;
}

/** What made a finished picture of image-desk, in the page's words. */
export function madeName(kind: string): string {
  switch (kind) {
    case "gacha":
      return "ガチャ";
    case "edit":
      return "加工";
    case "import":
      return "取込";
    default:
      return kind;
  }
}

/** The name a finished picture of image-desk goes by: what made it, its name or model, and its id there. */
export function finalName(final: DeskFinal): string {
  return [madeName(final.kind), final.name ?? final.model, `#${final.id}`]
    .filter(Boolean)
    .join(" ");
}

/** The finished pictures of a page read after `shown`, each once. */
export function moreFinals(shown: DeskFinal[], more: DeskFinal[]): DeskFinal[] {
  const seen = new Set(shown.map((final) => final.id));
  return [...shown, ...more.filter((final) => !seen.has(final.id))];
}

/** How many of a character's `count` pictures go into reference slots that hold `held` of `most`: after the ones there, or in their place. */
export function characterFit(
  count: number,
  held: number,
  most: number,
  replace: boolean,
): number {
  return Math.max(0, Math.min(count, replace ? most : most - held));
}

/** Why image-desk gave nothing to use, short (`text`), and as the desk said it (`detail`). */
export function deskTrouble(error: unknown): { text: string; detail: string } {
  if (!(error instanceof Refused)) {
    return {
      text: "video-desk に接続できません",
      detail: error instanceof Error ? error.message : String(error),
    };
  }
  const texts: Record<string, string> = {
    image_desk_unreachable: "image-desk に接続できません",
    image_desk_odd: "image-desk の応答の形が違います",
    image_desk_not_found: "image-desk にその絵がありません",
    image_desk_not_offered: "image-desk は設定されていません",
    image_desk_outdated: "image-desk が古い版で、この機能がありません",
  };
  return {
    text: texts[error.error] ?? "image-desk がエラーを返しました",
    detail: error.message,
  };
}

/** The hosts that name the machine video-desk runs on, from its own side. */
const LOOPBACK = new Set(["127.0.0.1", "localhost", "[::1]", "0.0.0.0"]);

/** Where the browser opens image-desk's page: the address of the settings, with a host that names video-desk's own machine put as the host the page was opened on. `null` without one. */
export function deskPage(
  url: string | null | undefined,
  here: { protocol: string; hostname: string },
): string | null {
  if (!url) {
    return null;
  }
  let page: URL;
  try {
    page = new URL(url);
  } catch {
    return null;
  }
  if (LOOPBACK.has(page.hostname)) {
    page.hostname = here.hostname;
  }
  return page.href;
}
