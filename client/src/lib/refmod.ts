export const MAX_REFMOD_PICTURES = 16;

export type RefmodPicture =
  | {
      key: string;
      kind: "asset";
      id: string;
      name: string;
      url: string;
      thumb: string;
    }
  | {
      key: string;
      kind: "file";
      file: File;
      name: string;
      preview: string;
    };

export function addRefmodPictures(
  current: RefmodPicture[],
  incoming: RefmodPicture[],
  max = MAX_REFMOD_PICTURES,
): { pictures: RefmodPicture[]; dropped: number } {
  const existingAssetIds = new Set(
    current
      .filter(
        (pic): pic is Extract<RefmodPicture, { kind: "asset" }> =>
          pic.kind === "asset",
      )
      .map((pic) => pic.id),
  );
  const next = [...current];
  let dropped = 0;
  for (const pic of incoming) {
    if (pic.kind === "asset") {
      if (existingAssetIds.has(pic.id)) {
        continue;
      }
      existingAssetIds.add(pic.id);
    }
    if (next.length >= max) {
      dropped += 1;
      continue;
    }
    next.push(pic);
  }
  return { pictures: next, dropped };
}

export function replaceRefmodPicture(
  current: RefmodPicture[],
  index: number,
  replacement: RefmodPicture,
): RefmodPicture[] {
  if (index < 0 || index >= current.length) {
    return current;
  }
  const next = [...current];
  next[index] = replacement;
  if (replacement.kind === "asset") {
    return next.filter(
      (pic, i) =>
        i === index || !(pic.kind === "asset" && pic.id === replacement.id),
    );
  }
  return next;
}

export function removeRefmodPicture(
  current: RefmodPicture[],
  index: number,
): RefmodPicture[] {
  if (index < 0 || index >= current.length) {
    return current;
  }
  return [...current.slice(0, index), ...current.slice(index + 1)];
}

export function moveRefmodPicture(
  current: RefmodPicture[],
  from: number,
  to: number,
): RefmodPicture[] {
  if (
    from === to ||
    from < 0 ||
    to < 0 ||
    from >= current.length ||
    to >= current.length
  ) {
    return current;
  }
  const next = [...current];
  const [moved] = next.splice(from, 1);
  next.splice(to, 0, moved);
  return next;
}

/** Suggests a valid, non-colliding RefMod stem (`<base>_v2`, `<base>_v3`, ...) within 64 ASCII chars. */
export function suggestRefmodCopyName(
  name: string,
  existingNames: readonly string[],
): string {
  const rawStem = name.split("/").pop() ?? name;
  const match = /^(.*)_v(\d+)$/.exec(rawStem);
  const base = (match ? match[1] : rawStem) || "refmod";
  let version = match ? Math.max(2, Number(match[2]) + 1) : 2;
  const takenStems = new Set(
    existingNames.map((entry) => entry.split("/").pop() ?? entry),
  );
  for (let tries = 0; tries < 200; tries += 1) {
    const suffix = `_v${version}`;
    const trimmedBase = base.slice(0, Math.max(1, 64 - suffix.length));
    const candidate = `${trimmedBase}${suffix}`;
    if (!takenStems.has(candidate)) {
      return candidate;
    }
    version += 1;
  }
  return `${base.slice(0, 60)}_copy`;
}

export function hasJapaneseText(text: string): boolean {
  return /[\u3040-\u30ff\u3400-\u9fff]/.test(text);
}

export function formatRefmodUpdated(unixSeconds: number): string {
  if (!Number.isFinite(unixSeconds) || unixSeconds <= 0) {
    return "";
  }
  const d = new Date(unixSeconds * 1000);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}/${pad(d.getMonth() + 1)}/${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}
