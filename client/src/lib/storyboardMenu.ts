// Pure declarative context-menu builders for Storyboard keyframes and video cuts.
// Nothing here touches the DOM or network.
import type { Info, Job } from "./api";
import { made as hasMade, viewed } from "./takes";
import {
  canCopyStyleFrom,
  canRefine,
  canUpscale,
  isMilestone,
} from "./workbench";

export type KfMenuAction =
  | "gacha"
  | "refine-still"
  | "bridge"
  | "copy-style"
  | "save"
  | "move-up"
  | "move-down"
  | "unpin"
  | "move-label"
  | "delete";

export type CutMenuAction =
  | "play-from"
  | "refine"
  | "upscale"
  | "retake"
  | "alt-cut"
  | "copy-style"
  | "toggle-milestone"
  | "archive"
  | "move-label"
  | "delete";

export type StoryboardMenuEntry<A extends string> =
  | {
      action: A;
      text: string;
      disabled?: boolean;
      note?: string;
      danger?: boolean;
    }
  | { separator: true };

/** Builds the right-click context menu entries for a Storyboard keyframe card. */
export function kfMenuEntries(opts: {
  kf: Job;
  index: number;
  total: number;
  nextKf: Job | null;
  stillsOffered: boolean;
}): StoryboardMenuEntry<KfMenuAction>[] {
  const { kf, index, total, nextKf, stillsOffered } = opts;
  const at = viewed(kf, null);
  const ready = hasMade(at);
  const copyable = canCopyStyleFrom(kf);
  const items: StoryboardMenuEntry<KfMenuAction>[] = [
    {
      action: "gacha",
      text: "ここからラフ動画を撮る",
      disabled: !ready,
      note: ready ? undefined : "まだ出来ていません",
    },
  ];
  if (stillsOffered) {
    items.push({
      action: "refine-still",
      text: "もう 1 段補正する",
      disabled: !ready,
      note: ready ? undefined : "まだ出来ていません",
    });
  }
  if (nextKf) {
    items.push({
      action: "bridge",
      text: `KF ${index} → KF ${index + 1} の本動画カットを撮る`,
      disabled: !ready,
      note: ready ? undefined : "まだ出来ていません",
    });
  }
  items.push({
    action: "copy-style",
    text: "プロンプトと設定画をコピー",
    disabled: !copyable,
    note: copyable ? undefined : "直接追加した画像です",
  });
  if (ready) {
    items.push({
      action: "save",
      text: "画像を保存（PNG）",
    });
  }
  items.push({ separator: true });
  if (total > 1) {
    items.push(
      {
        action: "move-up",
        text: "上へ移動",
        disabled: index <= 1,
      },
      {
        action: "move-down",
        text: "下へ移動",
        disabled: index >= total,
      },
    );
  }
  items.push(
    {
      action: "unpin",
      text: "KF 採用を解除（作業場へ戻す）",
    },
    {
      action: "move-label",
      text: "ラベルを移す",
    },
    { separator: true },
    {
      action: "delete",
      text: "削除",
      danger: true,
    },
  );
  return items;
}

/** Builds the right-click context menu entries for a Storyboard video cut card. */
export function cutMenuEntries(opts: {
  cut: Job;
  hasBridgePair: boolean;
  playable: boolean;
  info: Info | null;
}): StoryboardMenuEntry<CutMenuAction>[] {
  const { cut, hasBridgePair, playable, info } = opts;
  const at = viewed(cut, null);
  const ready = hasMade(at);
  const confirmed = isMilestone(cut);
  const copyable = canCopyStyleFrom(cut);
  const items: StoryboardMenuEntry<CutMenuAction>[] = [];

  if (ready && playable) {
    items.push({
      action: "play-from",
      text: "ここから通し再生",
    });
  }
  if (canRefine(cut, at)) {
    items.push({
      action: "refine",
      text: info?.upscale ? "清書する…" : "清書する（標準ステップ）",
    });
  } else if (info && canUpscale(cut, at, info)) {
    items.push({
      action: "upscale",
      text: "2 倍化する",
    });
  }
  items.push({
    action: "retake",
    text: "リテイク（条件を読み込む）",
    disabled: !copyable || (cut.templates?.length ?? 0) > 0,
  });
  if (hasBridgePair) {
    items.push({
      action: "alt-cut",
      text: "この区間の別案カットを撮る",
    });
  }
  items.push({
    action: "copy-style",
    text: "プロンプトと設定画をコピー",
    disabled: !copyable,
  });
  items.push({ separator: true });
  items.push({
    action: "toggle-milestone",
    text: confirmed ? "カット OK を解除" : "カット OK にする",
    disabled: !confirmed && !ready,
    note: !confirmed && !ready ? "まだ出来ていません" : undefined,
  });
  if (!confirmed) {
    items.push({
      action: "archive",
      text: "保管庫へ送る",
    });
  }
  items.push(
    {
      action: "move-label",
      text: "ラベルを移す",
    },
    { separator: true },
    {
      action: "delete",
      text: "削除",
      danger: true,
    },
  );
  return items;
}
