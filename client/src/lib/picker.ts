import type { Label } from "./api";

/** Where the pictures a reference picture is chosen from are: under the depot's label of the open label's name, of another label's name, or anywhere in the depot. */
export type Stock = "same" | "other" | "depot";

/**
 * The labels whose pictures are offered besides the open label's: under an ordinary label the
 * other ordinary ones, so that no picture of an R18 label goes into its jobs; under an R18
 * label every other one.
 */
export function otherLabels(labels: Label[], current: string): Label[] {
  const zoned = labels.some((label) => label.id === current && label.r18);
  return labels.filter(
    (label) => label.id !== current && (zoned || !label.r18),
  );
}

/** The query of `GET /api/depot/pictures` for a stock; `null` while there is nothing to list. */
export function depotQuery(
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
  return `?${new URLSearchParams({ label: listed, from: current }).toString()}`;
}
