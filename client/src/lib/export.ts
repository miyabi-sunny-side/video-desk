import type { Export, ExportStage, Info, Label } from "./api";

const NO_FFMPEG = "サーバーに ffmpeg がありません";
export const NO_VIDEOS = "出来た動画がありません";

/** Why the videos of a label cannot be joined for download now; `null` when they can. */
export function exportBlock(info: Info | null, label: Label): string | null {
  if (info && !info.ffmpeg) {
    return NO_FFMPEG;
  }
  return label.videos > 0 ? null : NO_VIDEOS;
}

/** Whether an export is still under way. */
export function exportRunning(exported: Export | null): boolean {
  return exported?.phase === "joining";
}

export interface ExportLine {
  text: string;
  tone: "busy" | "danger" | "done";
}

const STOPPED: Record<ExportStage, string> = {
  join: "動画をつなげませんでした",
  changed: "動画かラベルが変わったので、書き出しを止めました",
};

/** Where an export stands, in a few words. */
export function exportLine(exported: Export): ExportLine {
  switch (exported.phase) {
    case "joining":
      return {
        text: `動画をつないでいます（${exported.videos} 本）`,
        tone: "busy",
      };
    case "done":
      return { text: "書き出しました", tone: "done" };
    case "failed":
      return {
        text: STOPPED[exported.failure?.at ?? "join"],
        tone: "danger",
      };
  }
}

/** Why an export did not begin, as something the user can act on. */
export function exportRefusal(error: string, message: string): string {
  switch (error) {
    case "no_ffmpeg":
      return NO_FFMPEG;
    case "no_videos":
      return NO_VIDEOS;
    case "no_such_label":
      return "そのラベルはもうありません";
    default:
      return message;
  }
}
