// A picture given as a bot's face (PRD Hide Bot 2 B6): picked from the
// system's own picker and made into a small square before it leaves the
// page, since a face is drawn at most a few dozen pixels across and the core
// keeps one of at most 1 MiB (`DESK_BOT_PHOTO_BYTES`).

import type { AttachmentInput } from "./attachments";

/** The square a face is made into: twice the largest place it is drawn, for a sharp picture on a 2x screen. */
export const BOT_PHOTO_SIDE = 256;

/** Opens the system's picker for one picture; resolves with none when it was closed without a pick. */
export function pickPicture(): Promise<File | null> {
  return new Promise((resolve) => {
    // Made here rather than drawn: the picker is the system's, and the field only opens it.
    const field = document.createElement("input");
    field.type = "file";
    field.accept = "image/png,image/jpeg,image/webp,image/gif";
    field.hidden = true;
    const done = (picked: File | null) => {
      field.remove();
      resolve(picked);
    };
    field.addEventListener("change", () => done(field.files?.[0] ?? null), { once: true });
    field.addEventListener("cancel", () => done(null), { once: true });
    document.body.append(field);
    field.click();
  });
}

/** The middle square of a picture, `BOT_PHOTO_SIDE` across, as a PNG named after the picked file. */
export async function botPhoto(file: File): Promise<AttachmentInput> {
  const bitmap = await createImageBitmap(file);
  try {
    const side = Math.min(bitmap.width, bitmap.height);
    const canvas = document.createElement("canvas");
    canvas.width = BOT_PHOTO_SIDE;
    canvas.height = BOT_PHOTO_SIDE;
    const context = canvas.getContext("2d");
    if (!context) throw new Error("bot photo: no canvas");
    context.drawImage(bitmap, (bitmap.width - side) / 2, (bitmap.height - side) / 2, side, side, 0, 0, BOT_PHOTO_SIDE, BOT_PHOTO_SIDE);
    const blob = await new Promise<Blob>((resolve, reject) => canvas.toBlob((made) => (made ? resolve(made) : reject(new Error("bot photo: no picture"))), "image/png"));
    const dot = file.name.lastIndexOf(".");
    return { name: `${dot > 0 ? file.name.slice(0, dot) : file.name}.png`, bytes: new Uint8Array(await blob.arrayBuffer()) };
  } finally {
    bitmap.close();
  }
}
