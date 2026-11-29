import type { Label } from "./api";

/** Where the pictures a reference picture is chosen from are: under the open label, under another label, or across the whole local asset library. */
export type Stock = "same" | "other" | "all";

/** Every label besides the currently open one. */
export function otherLabels(labels: Label[], current: string): Label[] {
  return labels.filter((label) => label.id !== current);
}

/** The query of `GET /api/assets` for a stock; `null` while there is nothing to list. */
export function assetsQuery(
  stock: Stock,
  current: string,
  other: string | null,
): string | null {
  const listed = stock === "same" ? current : stock === "other" ? other : "";
  if (listed === null) {
    return null;
  }
  if (listed === "") {
    return "";
  }
  return `?${new URLSearchParams({ label: listed }).toString()}`;
}
