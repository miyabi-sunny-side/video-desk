// @vitest-environment node
// The stand-in for the desk (desk.ts) against the samples of the real one: tests/desk.rs keeps
// the samples to what the desk answers, and these keep the stand-in to the samples.
import { describe, expect, it } from "vitest";

import type { Asset, DeskAlbumPicture, Job } from "../lib/api";
import api from "../lib/api.ts?raw";
import {
  fakeDesk,
  matches,
  routes,
  routesOf,
  sample,
  samples,
  skeleton,
} from "./desk";

describe("the routes a source asks of the desk", () => {
  it("are read from fetch and from send, with what the calls fill in as {}", () => {
    const source = `
      export async function fetchInfo() { return json(await fetch("/api/info")); }
      async function one(label) { await fetch(\`/api/jobs?label=\${encodeURIComponent(label)}\`); }
      async function two(query = "") { await fetch(\`/api/assets\${query}\`); }
      async function three(label, jobs) { return send("PUT", \`/api/labels/\${label}/order\`, { jobs }); }
      async function four(id) { return (await send<Job | undefined>("DELETE", \`/api/jobs/\${id}\`)) ?? null; }
      async function five(id, seed) {
        return taken(
          await fetch(\`/api/jobs/\${id}/takes\`, {
            method: "POST",
            body: seed,
          }),
        );
      }
      async function six(form) { return taken(await fetch("/api/jobs", { method: "POST", body: form })); }
    `;
    expect(routesOf(source)).toEqual([
      "GET /api/info",
      "GET /api/jobs",
      "GET /api/assets",
      "PUT /api/labels/{}/order",
      "DELETE /api/jobs/{}",
      "POST /api/jobs/{}/takes",
      "POST /api/jobs",
    ]);
  });

  it("leave out a call that names no route of its own", () => {
    const source = `
      async function send<T>(method: string, url: string, body?: unknown): Promise<T> {
        return taken<T>(await fetch(url, { method, body: JSON.stringify(body) }));
      }
      async function picture(url) { return noted(await fetch(url)); }
    `;
    expect(routesOf(source)).toEqual([]);
  });

  it("are matched by a request of their method, whatever fills them in", () => {
    expect(matches("GET /api/jobs", "GET /api/jobs?label=default")).toBe(true);
    expect(matches("POST /api/jobs/{}/takes", "POST /api/jobs/j1/takes")).toBe(
      true,
    );
    expect(matches("POST /api/jobs/{}/takes", "POST /api/jobs/j1")).toBe(false);
    expect(matches("POST /api/jobs/{}/takes", "GET /api/jobs/j1/takes")).toBe(
      false,
    );
    expect(matches("DELETE /api/jobs/{}", "DELETE /api/jobs/")).toBe(false);
  });
});

describe("the skeleton of an answer", () => {
  it("is its keys and the types of its values, all the way down", () => {
    expect(
      skeleton({
        b: [1, 2],
        a: { c: null, d: "x" },
        e: [{ f: true }, { f: false }],
      }),
    ).toEqual({
      a: { c: "null", d: "string" },
      b: ["number"],
      e: [{ f: "boolean" }],
    });
  });

  it("tells apart a key that is missing, one more, and a value of another type", () => {
    const one = skeleton({ phase: "done", video: "v.mp4" });
    expect(skeleton({ phase: "done" })).not.toEqual(one);
    expect(skeleton({ phase: "done", video: "v.mp4", more: 1 })).not.toEqual(
      one,
    );
    expect(skeleton({ phase: "done", video: null })).not.toEqual(one);
  });
});

/** A reference picture, as the samples of the real desk have it. */
const PICTURE = {
  file: "ref1.png",
  width: 80,
  height: 40,
  name: "white.png",
  asset: "06cea122f3543d97",
};

/** A made still of one step that changes a picture with a reference picture, under the default label. */
function madeStill(desk: ReturnType<typeof fakeDesk>): Job {
  const one = desk.has("猫を白くする", "still");
  one.pictures = {
    ...one.pictures,
    base: { file: "base.png", width: 64, height: 36, name: "frame.png" },
    refs: [{ ...PICTURE }],
  };
  return one;
}

/** A frame the page drew, handed in to image-desk's inbox as the samples of the real desk were. */
function deposited(): FormData {
  const form = new FormData();
  form.append(
    "picture",
    new File([new Uint8Array(8)], "id-1-f0077.png", { type: "image/png" }),
  );
  form.append("note", "空を夕焼けにして");
  form.append("source_job", "id-1");
  form.append("source_take", "1");
  form.append("source_time", "3.2");
  return form;
}

/** Puts the stand-in where the real desk was when it gave each sample, and asks what was asked of it then. */
const situations: Record<
  string,
  (desk: ReturnType<typeof fakeDesk>) => Promise<Response>
> = {
  info: (desk) => desk.fetch("/api/info"),
  "info.one": () => fakeDesk({ info: "info.one" }).fetch("/api/info"),
  labels: (desk) => desk.fetch("/api/labels"),
  assets: (desk) => desk.fetch("/api/assets"),
  "assets.none": (desk) => {
    desk.stocks("default", []);
    return desk.fetch("/api/assets?label=default");
  },
  "assets.label": (desk) => {
    const kept = sample<{ assets: Asset[] }>("assets.label");
    desk.stocks("default", kept.body.assets);
    return desk.fetch("/api/assets?label=default");
  },
  "asset-added": (desk) => {
    const form = new FormData();
    form.set("label", "default");
    form.append("file", new File(["png"], "猫.png", { type: "image/png" }));
    return desk.fetch("/api/assets", { method: "POST", body: form });
  },
  "asset-patched": (desk) => {
    const id = desk.assets[0].id;
    return desk.fetch(`/api/assets/${id}`, {
      method: "PATCH",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ category: "pose", tags: ["立ち姿"] }),
    });
  },
  "asset-removed": (desk) => {
    const id = desk.assets[0].id;
    return desk.fetch(`/api/assets/${id}`, { method: "DELETE" });
  },
  "catalog-video-added": (desk) => {
    const form = new FormData();
    form.append("file", new File(["mp4"], "turn.mp4", { type: "video/mp4" }));
    form.set("role", "reference");
    form.set("category", "dance");
    form.set("tags", "ターン");
    return desk.fetch("/api/catalog/videos", { method: "POST", body: form });
  },
  "catalog-video-patched": async (desk) => {
    const form = new FormData();
    form.append("file", new File(["mp4"], "turn.mp4", { type: "video/mp4" }));
    form.set("role", "reference");
    form.set("category", "dance");
    form.set("tags", "ターン");
    const added = await (
      await desk.fetch("/api/catalog/videos", { method: "POST", body: form })
    ).json();
    return desk.fetch(`/api/catalog/videos/${added.id}`, {
      method: "PATCH",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ name: "360度ターン", tags: ["ターン", "全身"] }),
    });
  },
  "catalog-videos": async (desk) => {
    const form = new FormData();
    form.append("file", new File(["mp4"], "turn.mp4", { type: "video/mp4" }));
    form.set("role", "reference");
    form.set("category", "dance");
    form.set("tags", "ターン");
    await desk.fetch("/api/catalog/videos", { method: "POST", body: form });
    return desk.fetch("/api/catalog/videos");
  },
  "catalog-video-removed": async (desk) => {
    const form = new FormData();
    form.append("file", new File(["mp4"], "turn.mp4", { type: "video/mp4" }));
    form.set("role", "reference");
    form.set("category", "dance");
    form.set("tags", "ターン");
    const added = await (
      await desk.fetch("/api/catalog/videos", { method: "POST", body: form })
    ).json();
    return desk.fetch(`/api/catalog/videos/${added.id}`, { method: "DELETE" });
  },
  "export.none": (desk) => desk.fetch("/api/labels/default/export"),
  "export.done": (desk) => {
    desk.exported("default", "done");
    return desk.fetch("/api/labels/default/export");
  },
  "export-started": (desk) => {
    desk.has("一本目");
    return desk.fetch("/api/labels/default/export", { method: "POST" });
  },
  "export-forgotten": (desk) => {
    desk.exported("default", "done");
    return desk.fetch("/api/labels/default/export", { method: "DELETE" });
  },
  "export.failed": (desk) => {
    desk.exported("default", "failed");
    return desk.fetch("/api/labels/default/export");
  },
  "refused.export-running": (desk) => {
    // another export is asked for while one is under way
    desk.fails("POST /api/labels/{}/export", sample("refused.export-running"));
    return desk.fetch("/api/labels/default/export", { method: "POST" });
  },
  "refused.name-taken": (desk) => {
    // another label has the name
    desk.fails("PATCH /api/labels/{}", sample("refused.name-taken"));
    return desk.fetch(`/api/labels/${desk.label("講座").id}`, {
      method: "PATCH",
      body: JSON.stringify({ name: "未分類" }),
    });
  },
  "label-added": (desk) =>
    desk.fetch("/api/labels", {
      method: "POST",
      body: JSON.stringify({ name: "解説" }),
    }),
  "label-changed": (desk) =>
    desk.fetch(`/api/labels/${desk.label("解説").id}`, {
      method: "PATCH",
      body: JSON.stringify({ name: "解説 2" }),
    }),
  "labels-arranged": (desk) => {
    const added = desk.label("解説");
    return desk.fetch("/api/labels/order", {
      method: "PUT",
      body: JSON.stringify({ labels: [added.id, "default"] }),
    });
  },
  "label-removed": (desk) =>
    desk.fetch(`/api/labels/${desk.label("解説").id}`, { method: "DELETE" }),
  templates: (desk) => {
    desk.keeps(
      "default",
      { name: "線を細く", refs: [{ ...PICTURE }] },
      { name: "白い猫", refs: [{ ...PICTURE }] },
    );
    return desk.fetch("/api/labels/default/templates");
  },
  "template-added": (desk) => {
    const one = madeStill(desk);
    return desk.fetch("/api/labels/default/templates", {
      method: "POST",
      body: JSON.stringify({ job: one.id, take: 1, name: "白い猫" }),
    });
  },
  "template-added.changed": (desk) => {
    const one = madeStill(desk);
    desk.keeps("default", { name: "白い猫", refs: [{ ...PICTURE }] });
    return desk.fetch("/api/labels/default/templates", {
      method: "POST",
      body: JSON.stringify({
        job: one.id,
        take: 1,
        name: "線",
        prompt: "Thicken the lines.",
        model: "画像 Q",
      }),
    });
  },
  "refused.template-taken": (desk) => {
    // another template of the label has the name
    const one = madeStill(desk);
    desk.keeps("default", { name: "白い猫" });
    return desk.fetch("/api/labels/default/templates", {
      method: "POST",
      body: JSON.stringify({ job: one.id, take: 1, name: "白い猫" }),
    });
  },
  "template-changed": (desk) => {
    desk.keeps(
      "default",
      { name: "白い猫", refs: [{ ...PICTURE }] },
      { name: "線", refs: [{ ...PICTURE }] },
    );
    return desk.fetch(
      `/api/labels/default/templates/${desk.templates.get("default")![1].id}`,
      {
        method: "PATCH",
        body: JSON.stringify({ name: "線を細く", model: "画像 B" }),
      },
    );
  },
  "templates-arranged": (desk) => {
    desk.keeps(
      "default",
      { name: "白い猫", refs: [{ ...PICTURE }] },
      { name: "線を細く", refs: [{ ...PICTURE }] },
    );
    const [white, lines] = desk.templates.get("default")!;
    return desk.fetch("/api/labels/default/templates/order", {
      method: "PUT",
      body: JSON.stringify({ templates: [lines.id, white.id] }),
    });
  },
  "template-removed": (desk) => {
    desk.keeps(
      "default",
      { name: "線を細く", refs: [{ ...PICTURE }] },
      { name: "白い猫", refs: [{ ...PICTURE }] },
    );
    return desk.fetch(
      `/api/labels/default/templates/${desk.templates.get("default")![0].id}`,
      { method: "DELETE" },
    );
  },
  "template-pictures-added": (desk) => {
    desk.keeps(
      "default",
      { name: "線を細く", refs: [{ ...PICTURE }] },
      { name: "白い猫", refs: [{ ...PICTURE }] },
    );
    const form = new FormData();
    form.append("ref", new File(["png"], "hat.png", { type: "image/png" }));
    const [lines] = desk.templates.get("default")!;
    return desk.fetch(`/api/labels/default/templates/${lines.id}/pictures`, {
      method: "POST",
      body: form,
    });
  },
  "template-pictures-arranged": (desk) => {
    const hat = { file: "ref-2.png", width: 30, height: 20, name: "hat.png" };
    desk.keeps(
      "default",
      { name: "線を細く", refs: [{ ...PICTURE }, hat] },
      { name: "白い猫", refs: [{ ...PICTURE }] },
    );
    const [lines] = desk.templates.get("default")!;
    return desk.fetch(
      `/api/labels/default/templates/${lines.id}/pictures/order`,
      { method: "PUT", body: JSON.stringify({ refs: [hat.file, "ref1.png"] }) },
    );
  },
  "template-picture-removed": (desk) => {
    const hat = { file: "ref-2.png", width: 30, height: 20, name: "hat.png" };
    desk.keeps(
      "default",
      { name: "線を細く", refs: [hat, { ...PICTURE }] },
      { name: "白い猫", refs: [{ ...PICTURE }] },
    );
    const [lines] = desk.templates.get("default")!;
    return desk.fetch(
      `/api/labels/default/templates/${lines.id}/pictures/ref1.png`,
      { method: "DELETE" },
    );
  },
  flow: (desk) => desk.fetch("/api/labels/default/flow"),
  "flow-kept": (desk) => {
    desk.keeps("default", { name: "白い猫" }, { name: "線を細く" });
    const [white, lines] = desk.templates.get("default")!;
    return desk.fetch("/api/labels/default/flow", {
      method: "PUT",
      body: JSON.stringify({ templates: [white.id, lines.id], takes: 2 }),
    });
  },
  "ordered.templates": (desk) => {
    desk.keeps(
      "default",
      { name: "白い猫", model: "画像 A", refs: [{ ...PICTURE }] },
      { name: "線を細く", model: "画像 B", refs: [{ ...PICTURE }] },
    );
    const form = new FormData();
    form.set("kind", "still");
    form.set("label", "default");
    form.set("base", new File(["png"], "frame.png", { type: "image/png" }));
    for (const one of desk.templates.get("default")!) {
      form.append("templates", one.id);
    }
    form.set("takes", "1");
    return desk.fetch("/api/jobs", { method: "POST", body: form });
  },
  "refused.templates": (desk) => {
    // more takes than the desk makes
    desk.fails("POST /api/jobs", sample("refused.templates"));
    return desk.fetch("/api/jobs", { method: "POST", body: new FormData() });
  },
  refused: (desk) => {
    desk.fails("POST /api/jobs", sample("refused"));
    return desk.fetch("/api/jobs", { method: "POST", body: new FormData() });
  },
  "refused.gone": (desk) => {
    // the library no longer has the asset the order names
    desk.fails("POST /api/jobs", sample("refused.gone"));
    const form = new FormData();
    form.set("instruction", "一本目");
    form.set("ref", "asset:0000000000000000");
    return desk.fetch("/api/jobs", { method: "POST", body: form });
  },
  "refused.gone-first": (desk) => {
    // the same, the picture the video begins with
    desk.fails("POST /api/jobs", sample("refused.gone-first"));
    const form = new FormData();
    form.set("instruction", "一本目");
    form.set("first", "asset:0000000000000000");
    return desk.fetch("/api/jobs", { method: "POST", body: form });
  },
  ordered: (desk) => {
    const form = new FormData();
    form.set("instruction", "一本目");
    return desk.fetch("/api/jobs", { method: "POST", body: form });
  },
  "ordered.still": (desk) => {
    const form = new FormData();
    form.set("kind", "still");
    form.set("instruction", "一本目");
    return desk.fetch("/api/jobs", { method: "POST", body: form });
  },
  "ordered.raw": (desk) => {
    // a prompt and no words
    const form = new FormData();
    form.set("prompt", "A cat sleeps.");
    return desk.fetch("/api/jobs", { method: "POST", body: form });
  },
  "take-added": (desk) =>
    desk.fetch(`/api/jobs/${desk.has("一本目").id}/takes`, { method: "POST" }),
  // a take of the other video model, added to a job of the first
  "take-added.model": (desk) =>
    desk.fetch(`/api/jobs/${desk.has("一本目").id}/takes`, {
      method: "POST",
      body: JSON.stringify({ model: "本体 B" }),
    }),
  // a take of each model, the other first, added to a job of the first
  "take-added.models": (desk) =>
    desk.fetch(`/api/jobs/${desk.has("一本目").id}/takes`, {
      method: "POST",
      body: JSON.stringify({ models: ["本体 B", "本体 A"] }),
    }),
  cancelled: (desk) =>
    desk.fetch(`/api/jobs/${desk.has("一本目", "queued").id}/cancel`, {
      method: "POST",
    }),
  order: (desk) => {
    const [one, two] = [desk.has("一本目"), desk.has("二本目")];
    return desk.fetch("/api/labels/default/order", {
      method: "PUT",
      body: JSON.stringify({ jobs: [two.id, one.id] }),
    });
  },
  chosen: (desk) =>
    desk.fetch(`/api/jobs/${desk.has("一本目", "done-again").id}`, {
      method: "PATCH",
      body: JSON.stringify({ chosen: 2 }),
    }),
  "chosen.third": (desk) => {
    desk.leads("PATCH /api/jobs/{}", "chosen.third");
    return desk.fetch(`/api/jobs/${desk.has("一本目", "takes-made").id}`, {
      method: "PATCH",
      body: JSON.stringify({ chosen: 3 }),
    });
  },
  "chosen.still-fourth": (desk) => {
    desk.leads("PATCH /api/jobs/{}", "chosen.still-fourth");
    return desk.fetch(
      `/api/jobs/${desk.has("一本目", "still-takes-stopped").id}`,
      { method: "PATCH", body: JSON.stringify({ chosen: 4 }) },
    );
  },
  "chosen.second": (desk) => {
    desk.leads("PATCH /api/jobs/{}", "chosen.second");
    return desk.fetch(`/api/jobs/${desk.has("一本目", "takes-all-made").id}`, {
      method: "PATCH",
      body: JSON.stringify({ chosen: 2 }),
    });
  },
  retaken: (desk) =>
    desk.fetch(
      `/api/jobs/${desk.has("一本目", "failed-again").id}/takes/1/retake`,
      {
        method: "POST",
      },
    ),
  "take-deleted": (desk) =>
    desk.fetch(`/api/jobs/${desk.has("一本目", "done-again").id}/takes/2`, {
      method: "DELETE",
    }),
  "chosen.three-second": (desk) => {
    desk.leads("PATCH /api/jobs/{}", "chosen.three-second");
    return desk.fetch(`/api/jobs/${desk.has("一本目", "takes-three").id}`, {
      method: "PATCH",
      body: JSON.stringify({ chosen: 2 }),
    });
  },
  "chosen.three-third": (desk) => {
    desk.leads("PATCH /api/jobs/{}", "chosen.three-third");
    return desk.fetch(`/api/jobs/${desk.has("一本目", "takes-three").id}`, {
      method: "PATCH",
      body: JSON.stringify({ chosen: 3 }),
    });
  },
  "chosen.five-second": (desk) => {
    desk.leads("PATCH /api/jobs/{}", "chosen.five-second");
    return desk.fetch(`/api/jobs/${desk.has("一本目", "takes-five").id}`, {
      method: "PATCH",
      body: JSON.stringify({ chosen: 2 }),
    });
  },
  "chosen.five-third": (desk) => {
    desk.leads("PATCH /api/jobs/{}", "chosen.five-third");
    return desk.fetch(`/api/jobs/${desk.has("一本目", "takes-five").id}`, {
      method: "PATCH",
      body: JSON.stringify({ chosen: 3 }),
    });
  },
  "chosen.four-third": (desk) => {
    desk.leads("PATCH /api/jobs/{}", "chosen.four-third");
    return desk.fetch(`/api/jobs/${desk.has("一本目", "takes-all-made").id}`, {
      method: "PATCH",
      body: JSON.stringify({ chosen: 3 }),
    });
  },
  "settled.second": (desk) => {
    desk.leads("POST /api/jobs/{}/takes/{}/settle", "settled.second");
    const one = desk.has("一本目", "takes-all-made");
    return desk.fetch(`/api/jobs/${one.id}/takes/2/settle`, { method: "POST" });
  },
  "settled.stopping": (desk) => {
    desk.leads("POST /api/jobs/{}/takes/{}/settle", "settled.stopping");
    const one = desk.has("一本目", "settled-two-making");
    return desk.fetch(`/api/jobs/${one.id}/takes/2/settle`, { method: "POST" });
  },
  "deleted.making": (desk) => {
    desk.leads("DELETE /api/jobs/{}", "deleted.making");
    const one = desk.has("一本目", "generating");
    return desk.fetch(`/api/jobs/${one.id}`, { method: "DELETE" });
  },
  "take-stopping": (desk) => {
    desk.leads("DELETE /api/jobs/{}/takes/{}", "take-stopping");
    const one = desk.has("一本目", "takes-adopted-making");
    return desk.fetch(`/api/jobs/${one.id}/takes/5`, { method: "DELETE" });
  },
  settled: (desk) =>
    desk.fetch(
      `/api/jobs/${desk.has("一本目", "done-again").id}/takes/2/settle`,
      {
        method: "POST",
      },
    ),
  deleted: (desk) =>
    desk.fetch(`/api/jobs/${desk.has("一本目").id}`, { method: "DELETE" }),
  moved: (desk) => {
    const label = desk.label("移す先");
    return desk.fetch(`/api/jobs/${desk.has("一本目").id}`, {
      method: "PATCH",
      body: JSON.stringify({ label: label.id }),
    });
  },
  milestone: (desk) => {
    const one = desk.has("一本目");
    one.took.swapping = 60;
    one.takes[0].took.swapping = 60;
    one.takes[0].sample_steps = 2;
    (one as unknown as Record<string, unknown>).sample_steps = 2;
    return desk.fetch(`/api/jobs/${one.id}`, {
      method: "PATCH",
      body: JSON.stringify({ milestone: true }),
    });
  },
  refined: (desk) => {
    const one = desk.has("一本目");
    one.milestone = true;
    one.took.swapping = 60;
    one.takes[0].took.swapping = 60;
    one.takes[0].sample_steps = 2;
    (one as unknown as Record<string, unknown>).sample_steps = 2;
    return desk.fetch(`/api/jobs/${one.id}/takes/1/refine`, {
      method: "POST",
    });
  },
  upscaled: (desk) => {
    const one = desk.has("一本目", "done-again");
    one.milestone = true;
    one.took.swapping = 60;
    one.takes[0].took.swapping = 60;
    one.takes[0].sample_steps = 2;
    delete one.takes[1].sample_steps;
    one.takes[1].refined_from = 1;
    one.takes[1].took.writing = null;
    (one as unknown as Record<string, unknown>).sample_steps = 2;
    return desk.fetch(`/api/jobs/${one.id}/takes/2/upscale`, {
      method: "POST",
    });
  },
  keyframe: (desk) => {
    const form = new FormData();
    form.set("label", "default");
    form.set("title", "最初のカット");
    form.append("picture", new File(["png"], "kf.png", { type: "image/png" }));
    return desk.fetch("/api/jobs/keyframe", { method: "POST", body: form });
  },
  cutout: async (desk) => {
    const form = new FormData();
    form.set("label", "default");
    form.set("title", "最初のカット");
    form.append("picture", new File(["png"], "kf.png", { type: "image/png" }));
    const res = await desk.fetch("/api/jobs/keyframe", {
      method: "POST",
      body: form,
    });
    const one = (await res.json()) as { id: string };
    return desk.fetch(`/api/jobs/${one.id}/takes/1/remove-background`, {
      method: "POST",
    });
  },
  rippled: (desk) => {
    const one = desk.has("猫が振り向く", "done");
    const form = new FormData();
    form.set("time_1", "0.5");
    form.set("note", "赤ジャケット");
    form.append(
      "anchor_1",
      new File(["png"], "edited.png", { type: "image/png" }),
    );
    return desk.fetch(`/api/jobs/${one.id}/takes/1/ripple`, {
      method: "POST",
      body: form,
    });
  },
  picture: (desk) =>
    desk.fetch(
      `/api/jobs/${desk.has("一本目", "pictures").id}/pictures/first.png`,
    ),
  still: (desk) =>
    desk.fetch(`/api/jobs/${desk.has("一本目", "still").id}/takes/1/still`),
  midway: (desk) =>
    desk.fetch(
      `/api/jobs/${desk.has("一本目", "still-steps").id}/takes/1/midway/1`,
    ),
  refmods: (desk) => {
    desk.refmodsAvailable = true;
    desk.refmods.push("moka");
    desk.refmodItems.set("moka", {
      name: "moka",
      dir: "",
      kind: "image",
      tokens: 1024,
      members: 1,
      resolution: 1024,
      description: "2D anime girl with white hair and twin-cat choker.",
      assets: [
        {
          id: "0000000000000001",
          name: "sheet.png",
          url: "/api/assets/0000000000000001",
          thumb: "/api/assets/0000000000000001/thumb",
        },
      ],
      can_manage: false,
      can_overwrite: false,
      can_decode: true,
      updated_unix: 1800000000,
    });
    return desk.fetch("/api/refmods");
  },
  "refmod-created": (desk) => {
    const form = new FormData();
    form.set("name", "moka");
    form.set("resolution", "1024");
    form.append("ref", new File(["png"], "sheet.png", { type: "image/png" }));
    return desk.fetch("/api/refmods", { method: "POST", body: form });
  },
  "refmod-updated": (desk) => {
    desk.refmodsAvailable = true;
    desk.refmods.push("moka");
    desk.refmodItems.set("moka", {
      name: "moka",
      dir: "",
      kind: "image",
      tokens: 1024,
      members: 1,
      resolution: 1024,
      description: "Initial",
      assets: [
        {
          id: "0000000000000001",
          name: "sheet.png",
          url: "/api/assets/0000000000000001",
          thumb: "/api/assets/0000000000000001/thumb",
        },
      ],
      can_manage: false,
      can_overwrite: false,
      can_decode: true,
      updated_unix: 1800000000,
    });
    return desk.fetch("/api/refmods/moka", {
      method: "PATCH",
      body: JSON.stringify({ description: "Updated appearance summary." }),
    });
  },
  "refmod-deleted": (desk) => {
    desk.refmodsAvailable = true;
    desk.refmods.push("moka");
    return desk.fetch("/api/refmods/moka", { method: "DELETE" });
  },
  "refmod-rebaked": (desk) => {
    desk.refmodsAvailable = true;
    desk.refmods.push("alt/moka");
    desk.refmodItems.set("alt/moka", {
      name: "alt/moka",
      dir: "alt",
      kind: "image",
      tokens: 1024,
      members: 1,
      resolution: 1024,
      description: "",
      assets: [],
      can_manage: true,
      can_overwrite: true,
      can_decode: true,
      updated_unix: 1800000000,
    });
    const form = new FormData();
    form.set("resolution", "2048");
    form.set("description", "Handwritten appearance summary.");
    form.append("ref", new File(["png"], "sheet2.png", { type: "image/png" }));
    return desk.fetch("/api/refmods/alt/moka", { method: "PUT", body: form });
  },
  "refmod-translated": (desk) =>
    desk.fetch("/api/refmod-translate", {
      method: "POST",
      body: JSON.stringify({ text: "銀髪ショート・青い目", name: "alt/moka" }),
    }),
  "cue-translated": (desk) =>
    desk.fetch("/api/cue-translate", {
      method: "POST",
      body: JSON.stringify({
        text: "カメラを見て微笑む",
        context: "A girl stands on stage.",
      }),
    }),
  "image-desk-finals": (desk) => {
    desk.info.image_desk = true;
    return desk.fetch("/api/image-desk/finals");
  },
  "image-desk-finals.unreachable": (desk) => {
    desk.info.image_desk = true;
    desk.fails(
      "GET /api/image-desk/finals",
      sample("image-desk-finals.unreachable"),
    );
    return desk.fetch("/api/image-desk/finals");
  },
  "image-desk-labels": (desk) => {
    desk.info.image_desk = true;
    desk.album.push(
      ...sample<{ pictures: DeskAlbumPicture[] }>("image-desk-album").body
        .pictures,
    );
    return desk.fetch("/api/image-desk/labels");
  },
  "image-desk-labels.outdated": (desk) => {
    desk.info.image_desk = true;
    desk.fails(
      "GET /api/image-desk/labels",
      sample("image-desk-labels.outdated"),
    );
    return desk.fetch("/api/image-desk/labels");
  },
  "image-desk-album": (desk) => {
    desk.info.image_desk = true;
    desk.album.push(
      ...sample<{ pictures: DeskAlbumPicture[] }>("image-desk-album").body
        .pictures,
    );
    return desk.fetch("/api/image-desk/album?labels=1");
  },
  "image-desk-deposited": (desk) => {
    desk.info.image_desk = true;
    return desk.fetch("/api/image-desk/inbox", {
      method: "POST",
      body: deposited(),
    });
  },
  "image-desk-deposited.refused": (desk) => {
    desk.info.image_desk = true;
    desk.fails(
      "POST /api/image-desk/inbox",
      sample("image-desk-deposited.refused"),
    );
    return desk.fetch("/api/image-desk/inbox", {
      method: "POST",
      body: deposited(),
    });
  },
  "image-desk-deposited.outdated": (desk) => {
    desk.info.image_desk = true;
    desk.fails(
      "POST /api/image-desk/inbox",
      sample("image-desk-deposited.outdated"),
    );
    return desk.fetch("/api/image-desk/inbox", {
      method: "POST",
      body: deposited(),
    });
  },
  "image-desk-characters": (desk) => {
    desk.info.image_desk = true;
    return desk.fetch("/api/image-desk/characters");
  },
  "image-desk-imported": (desk) => {
    desk.info.image_desk = true;
    return desk.fetch("/api/image-desk/import", {
      method: "POST",
      body: JSON.stringify({ pictures: [5, 3], label: "default" }),
    });
  },
  "voice-voices": (desk) => desk.fetch("/api/voice/voices"),
  "voice-generations": (desk) => desk.fetch("/api/voice/generations"),
  "voice-speech": (desk) =>
    desk.fetch("/api/voice/speech", {
      method: "POST",
      body: JSON.stringify({ voice_id: 1, text: "おはよう！", speed: 1.0 }),
    }),
  "refmod-decoded": (desk) => {
    desk.refmodsAvailable = true;
    desk.refmods.push("alt/moka");
    desk.refmodItems.set("alt/moka", {
      name: "alt/moka",
      dir: "alt",
      kind: "image",
      tokens: 1024,
      members: 1,
      resolution: 2048,
      description: "Handwritten appearance summary.",
      assets: [],
      can_manage: true,
      can_overwrite: true,
      can_decode: true,
      updated_unix: 1800000000,
    });
    return desk.fetch("/api/refmod-decode", {
      method: "POST",
      body: JSON.stringify({ name: "alt/moka" }),
    });
  },
  "refmod-described": (desk) => {
    const form = new FormData();
    form.set("name", "moka");
    form.append("ref", new File(["png"], "preview.png", { type: "image/png" }));
    return desk.fetch("/api/refmod-describe", { method: "POST", body: form });
  },
  "refmod-cloned": (desk) => {
    desk.refmodsAvailable = true;
    desk.refmods.push("alt/moka");
    desk.refmodItems.set("alt/moka", {
      name: "alt/moka",
      dir: "alt",
      kind: "image",
      tokens: 1024,
      members: 1,
      resolution: 2048,
      description: "Handwritten appearance summary.",
      assets: [
        {
          id: "0000000000000001",
          name: "sheet.png",
          url: "/api/assets/0000000000000001",
          thumb: "/api/assets/0000000000000001/thumb",
        },
      ],
      can_manage: true,
      can_overwrite: true,
      can_decode: true,
      updated_unix: 1800000000,
    });
    return desk.fetch("/api/refmod-clone", {
      method: "POST",
      body: JSON.stringify({ name: "alt/moka", new_name: "moka_v2" }),
    });
  },
  hold: (desk) => desk.fetch("/api/hold"),
  "hold-placed": (desk) =>
    desk.fetch("/api/hold", {
      method: "PUT",
      body: JSON.stringify({ by: "画面", reason: "画面から", minutes: null }),
    }),
  "hold-lifted": (desk) => {
    desk.holdBy("画面", "画面から", null);
    return desk.fetch("/api/hold", { method: "DELETE" });
  },
  "hold.agent": (desk) => {
    // one take is made and one waits, while an agent holds the queue for a while
    desk.has("一本目", "generating");
    desk.has("二本目", "queued");
    desk.holdBy("render", "描画の確認", 30);
    return desk.fetch("/api/hold");
  },
};
// the jobs as each state lists them
for (const name of Object.keys(samples).filter((one) =>
  one.startsWith("jobs."),
)) {
  situations[name] = (desk) => {
    desk.has("一本目", name.slice("jobs.".length));
    return desk.fetch("/api/jobs?label=default");
  };
}

describe("the stand-in for the desk", () => {
  it("is put where each sample was given", () => {
    expect(Object.keys(situations).sort()).toEqual(Object.keys(samples).sort());
  });

  for (const [name, situation] of Object.entries(situations)) {
    it(`answers as sample ${name} does: its status, its type and the skeleton of its body`, async () => {
      const kept = samples[name];
      const answer = await situation(fakeDesk());
      expect(answer.status).toBe(kept.status);
      const type = answer.headers.get("content-type");
      expect(type).toBe(kept.type);
      const body = type === "application/json" ? await answer.json() : null;
      expect(skeleton(body)).toEqual(skeleton(kept.body));
    });
  }

  it("answers every route the page asks of the desk (src/lib/api.ts)", () => {
    const asked = routesOf(api);
    expect(asked.length).toBeGreaterThan(15);
    expect(asked.filter((route) => !routes.includes(route))).toEqual([]);
  });

  it("answers no route without a sample, and every sample is of a route it answers", () => {
    const kept = Object.values(samples).map((one) => one.asked);
    expect(
      routes.filter((route) => !kept.some((asked) => matches(route, asked))),
    ).toEqual([]);
    expect(
      kept.filter((asked) => !routes.some((route) => matches(route, asked))),
    ).toEqual([]);
  });
});

describe("what a test makes the stand-in do", () => {
  it("holds the answers to a route until it is released", async () => {
    const desk = fakeDesk();
    desk.hold("GET /api/labels");
    let answered = false;
    const asked = desk.fetch("/api/labels").then(() => (answered = true));
    await new Promise((go) => setTimeout(go, 10));
    expect(answered).toBe(false);
    desk.release("GET /api/labels");
    await asked;
    expect(answered).toBe(true);
  });

  it("fails a route as a desk that cannot be reached, or with a sample's answer, until it is mended", async () => {
    const desk = fakeDesk();
    desk.fails("GET /api/jobs");
    await expect(desk.fetch("/api/jobs?label=default")).rejects.toThrow(
      TypeError,
    );
    desk.fails("*");
    await expect(desk.fetch("/api/info")).rejects.toThrow(TypeError);
    desk.mends("*");
    desk.fails("POST /api/jobs", sample("refused"));
    const refused = await desk.fetch("/api/jobs", { method: "POST" });
    expect(refused.status).toBe(400);
    desk.mends("GET /api/jobs");
    desk.mends("POST /api/jobs");
    expect((await desk.fetch("/api/jobs?label=default")).status).toBe(200);
  });

  it("names its version in every answer", async () => {
    const desk = fakeDesk();
    desk.version = "99.0.0";
    const answer = await desk.fetch("/api/labels");
    expect(answer.headers.get("x-desk-version")).toBe("99.0.0");
  });

  it("keeps what it was asked, and what it does not know", async () => {
    const desk = fakeDesk();
    await desk.fetch("/api/labels", {
      method: "POST",
      body: JSON.stringify({ name: "解説" }),
    });
    await desk.fetch("/api/nothing");
    expect(desk.asked.map(({ method, path }) => `${method} ${path}`)).toEqual([
      "POST /api/labels",
      "GET /api/nothing",
    ]);
    expect(desk.asked[0].body).toEqual({ name: "解説" });
    expect(desk.strays).toEqual(["GET /api/nothing"]);
  });

  it("holds the queue for each name once, and lifts one hold by its name or every hold", async () => {
    const desk = fakeDesk();
    const put = (by: string, minutes?: number | null) =>
      desk.fetch("/api/hold", {
        method: "PUT",
        body: JSON.stringify({ by, reason: "確認", minutes }),
      });
    await put("a");
    await put("b", null);
    const again = await (await put("a", 5)).json();
    expect(again.holds.map((one: { by: string }) => one.by)).toEqual([
      "a",
      "b",
    ]);
    expect(again.holds[0].until_unix - again.holds[0].since_unix).toBe(300);
    expect(again.holds[1].until_unix).toBeNull();
    const lifted = await desk.fetch("/api/hold?by=a", { method: "DELETE" });
    expect((await lifted.json()).holds).toHaveLength(1);
    await desk.fetch("/api/hold", { method: "DELETE" });
    expect(desk.holds).toEqual([]);
  });

  it("makes a job of a state with the words and the fields it is given", () => {
    const desk = fakeDesk();
    const job = desk.has("一本目", "generating", { seconds: 1 });
    expect(job.instruction).toBe("一本目");
    expect(job.phase).toBe("generating");
    expect(job.seconds).toBe(1);
    expect(job.prompt).toContain("一本目");
    expect(job.prompt).not.toContain(sample<Job>("ordered").body.instruction);
    desk.becomes(job.id, "done");
    expect([job.phase, job.seconds, job.instruction]).toEqual([
      "done",
      1,
      "一本目",
    ]);
    expect(job.video).toBe("video.mp4");
  });
});
