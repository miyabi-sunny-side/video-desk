import { describe, expect, it } from "vitest";

import { Refused } from "./api";
import { depositTrouble } from "./deposit";

describe("depositTrouble", () => {
  it("tells why a picture was not handed in, by the desk's reason", () => {
    const refused = (error: string, message = "") =>
      depositTrouble(new Refused(error, message, null));
    expect(
      refused("image_desk_failed", "the inbox holds 100 pictures"),
    ).toEqual({
      text: "image-desk に断られました",
      detail: "the inbox holds 100 pictures",
    });
    expect(refused("image_desk_outdated", "no such route")).toEqual({
      text: "この image-desk には受信箱がありません（古い版）",
      detail: "no such route",
    });
    expect(refused("picture_gone", "that still is gone")).toEqual({
      text: "その絵はもうありません",
      detail: "that still is gone",
    });
    expect(refused("invalid", "note: at most 500 characters")).toEqual({
      text: "預けられませんでした",
      detail: "note: at most 500 characters",
    });
    // as image-desk is told elsewhere
    expect(refused("image_desk_unreachable", "connection refused")).toEqual({
      text: "image-desk に接続できません",
      detail: "connection refused",
    });
    expect(depositTrouble(new TypeError("Failed to fetch"))).toEqual({
      text: "video-desk に接続できません",
      detail: "Failed to fetch",
    });
  });
});
