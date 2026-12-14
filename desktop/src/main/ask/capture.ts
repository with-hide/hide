// The picture in an ask bundle, taken by the app itself at the press (D2,
// D7): one capture of every display through Electron, before the overlay
// shows, so the picture is the screen as the person saw it when they
// pressed, with no window shadow and nothing of Hide's overlay in it. A
// window or a region is cut from it and scaled to the bundle's long edge.

import { desktopCapturer, type Display, type NativeImage, type Rectangle } from "electron";
import { ASK_LIMITS, type AskImage } from "../../../../web/src/hostAsk";
import type { Coords } from "./coords";

export type ScreenShot = { dip: Rectangle; image: NativeImage };

/** JPEG quality: a full Slack window measured 132 KB at the long edge's 1568 px. */
const JPEG_QUALITY = 82;

/** Every display at its full pixel size, or null when the system gave no picture (no Screen Recording grant on macOS). */
export async function captureScreens(displays: readonly Display[]): Promise<ScreenShot[] | null> {
  const width = Math.max(...displays.map((display) => Math.round(display.bounds.width * display.scaleFactor)));
  const height = Math.max(...displays.map((display) => Math.round(display.bounds.height * display.scaleFactor)));
  const sources = await desktopCapturer.getSources({ types: ["screen"], thumbnailSize: { width, height } });
  const shots: ScreenShot[] = [];
  for (const display of displays) {
    const source = sources.find((candidate) => candidate.display_id === String(display.id));
    if (source && !source.thumbnail.isEmpty()) shots.push({ dip: display.bounds, image: source.thumbnail });
  }
  return shots.length > 0 ? shots : null;
}

function intersect(a: Rectangle, b: Rectangle): Rectangle | null {
  const x = Math.max(a.x, b.x);
  const y = Math.max(a.y, b.y);
  const right = Math.min(a.x + a.width, b.x + b.width);
  const bottom = Math.min(a.y + a.height, b.y + b.height);
  return right > x && bottom > y ? { x, y, width: right - x, height: bottom - y } : null;
}

/**
 * The part of the press-time screen under `dip`, from the display that holds
 * most of it, as the bundle's JPEG; null when no display shows any of it.
 */
export function cropShot(shots: readonly ScreenShot[], dip: Rectangle, coords: Coords): AskImage | null {
  let best: { shot: ScreenShot; part: Rectangle } | null = null;
  for (const shot of shots) {
    const part = intersect(shot.dip, dip);
    if (part && (!best || part.width * part.height > best.part.width * best.part.height)) best = { shot, part };
  }
  if (!best) return null;
  const { shot, part } = best;
  // A thumbnail may be scaled to fit the largest display's box, so its own size says how many pixels a DIP is.
  const scale = shot.image.getSize().width / shot.dip.width;
  const pixels = { x: Math.round((part.x - shot.dip.x) * scale), y: Math.round((part.y - shot.dip.y) * scale), width: Math.round(part.width * scale), height: Math.round(part.height * scale) };
  if (pixels.width < 1 || pixels.height < 1) return null;
  let image = shot.image.crop(pixels);
  const longEdge = Math.max(pixels.width, pixels.height);
  if (longEdge > ASK_LIMITS.imageLongEdge) {
    const factor = ASK_LIMITS.imageLongEdge / longEdge;
    image = image.resize({ width: Math.round(pixels.width * factor), height: Math.round(pixels.height * factor), quality: "best" });
  }
  const size = image.getSize();
  const area = coords.toNative(part);
  return {
    mime: "image/jpeg",
    data: image.toJPEG(JPEG_QUALITY).toString("base64"),
    width: size.width,
    height: size.height,
    area: [Math.round(area.x), Math.round(area.y), Math.round(area.width), Math.round(area.height)],
    scale: Math.round((size.width / area.width) * 1000) / 1000,
  };
}
