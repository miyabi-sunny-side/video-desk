// What a label keeps of a still that came out well, to make it again from another picture: the
// templates. Nothing here touches the page.
import { Refused, type Job, type Picture, type Take } from "./api";
import type { Pick } from "./view";

/** How many characters a name has at most, as the desk keeps it. */
export const NAME_MAX = 24;

/** Why `take` of `job`, a still, cannot be kept as a template, as its button says it: `null` when it can. Only a take that made its still, of a still of one step that changes a picture. */
export function unsavable(job: Job, take: Take | undefined): string | null {
  if ((job.steps?.length ?? 0) > 0) {
    return "段が 1 つの静止画で使えます";
  }
  if (!job.pictures.base) {
    return "元画像のある静止画で使えます";
  }
  return take?.phase === "done" ? null : "出来た候補で使えます";
}

/** The name a template is first given: the head of what was asked, on one line. */
export function firstName(words: string): string {
  const line = words.split(/\s+/).filter(Boolean).join(" ");
  return [...line].slice(0, NAME_MAX).join("");
}

/** How many more reference pictures a template with `refs` takes: a still takes `most` pictures (`max_still_pictures`), the one it changes among them. */
export function pictureRoom(refs: readonly Picture[], most: number): number {
  return Math.max(0, most - 1 - refs.length);
}

/** What pictures added to a template are sent as: a file as it is, an item of the depot by its name. A picture that is gone is not sent. */
export function pictureSources(picks: readonly Pick[]): (File | string)[] {
  return picks.flatMap((pick): (File | string)[] => {
    switch (pick.kind) {
      case "file":
        return [pick.file];
      case "depot":
        return [`depot:${pick.source}/${pick.path}`];
      case "gone":
        return [];
    }
  });
}

/** Why a change to the templates was not made, as the page tells it. */
export function templateProblem(error: unknown): string {
  if (!(error instanceof Refused)) {
    return "できませんでした。もう一度試してください";
  }
  const told: Record<string, string> = {
    template_taken: "同じ名前の調整テンプレートが在ります",
    name_empty: "名前を付けてください",
    name_too_long: "名前が長すぎます",
    prompt_empty: "prompt を書いてください",
    prompt_too_long: "prompt が長すぎます",
    templates_full: "これ以上保存できません",
    no_such_template: "その調整テンプレートはもう在りません",
    no_such_model: "そのモデルは今は選べません",
    no_such_job: "その静止画はもう在りません",
    not_one_step: "段が 1 つで元画像のある静止画だけ保存できます",
    not_made: "出来た候補だけ保存できます",
    no_such_label: "このラベルはもう在りません",
    template_not_offered: "モデルが今は選べない調整テンプレートが在ります",
    too_many_steps: "調整テンプレートが多すぎます",
    takes_out_of_range: "提示数が範囲の外です",
    base_missing: "コマを切り出せませんでした",
    too_many_refs: "設定画はこれ以上足せません",
    no_such_picture: "その設定画はもう在りません",
    picture_unusable: "絵を読めません（PNG・JPEG・WebP の絵を選んでください）",
    picture_gone: "その絵はもう在りません",
    label_zoned: "R18 のラベルの絵です。このラベルでは使えません",
    depot_unavailable:
      "depot から絵を取れませんでした。少し待って、もう一度試してください",
  };
  return told[error.error] ?? error.message;
}
