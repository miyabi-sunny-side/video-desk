// Handing a picture in to image-desk's inbox: why it was not.
import { Refused } from "./api";
import { deskTrouble } from "./picker";

/** Why a picture was not handed in to image-desk's inbox: a short text and image-desk's own words. */
export function depositTrouble(error: unknown): {
  text: string;
  detail: string;
} {
  const texts: Record<string, string> = {
    image_desk_failed: "image-desk に断られました",
    image_desk_outdated: "この image-desk には受信箱がありません（古い版）",
    picture_gone: "その絵はもうありません",
    invalid: "預けられませんでした",
  };
  if (error instanceof Refused && error.error in texts) {
    return { text: texts[error.error], detail: error.message };
  }
  return deskTrouble(error);
}
