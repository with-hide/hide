// The picture in an ask bundle, taken by the app itself (D2, D7).
//
// A window pick's picture is that window alone, as it was drawn at the press,
// whatever stood in front of it (Electron's window source of the window
// agent-desktop names `w-<n>`, `window:<n>:0`), every window's taken in one
// capture started at the press, at the window's own pixels; a window with none has no picture, never a cut of the
// screen with other windows in it. A region's picture is cut from one capture of
// every display taken at the press, before anything of the app's own shows,
// since a region is what the screen showed there. Either is scaled to the
// bundle's long edge.

import fs from "node:fs";
import path from "node:path";
import { desktopCapturer, nativeImage, type Display, type NativeImage, type Rectangle } from "electron";
import { ASK_LIMITS, type AskImage } from "../../../../web/src/hostAsk";
import type { AdRect } from "./agentDesktop";
import type { Coords } from "./coords";
import type { Picture } from "./act/shots";
import { area, intersect, type Rect } from "./rect";
import { SerialChild } from "./serial";

/** A display's picture; `scaleFactor` is the display's own, since one capture fits every display to the largest one's size. */
export type ScreenShot = { dip: Rectangle; image: NativeImage; scaleFactor: number };

/** JPEG quality: a full Slack window measured 132 KB at the long edge's 1568 px. */
const JPEG_QUALITY = 82;
/** All windows' pictures measured 0.22 to 0.27 s on a Mac with seven windows; past this the pick goes on without one. */
const CAPTURE_DEADLINE_MS = 4_000;

/** The capture of each kind still running, a stalled one included; while one runs, no other of its kind starts. */
const running: Record<"screen" | "window", Promise<unknown> | null> = { screen: null, window: null };

/**
 * The capture `start` begins, or null when it has not answered by the
 * deadline, or when one of its kind is still running from an earlier press:
 * a stalled capture holds no press, never piles up, and its picture, when it
 * comes, belongs to no later press.
 */
function bounded<T>(kind: "screen" | "window", start: () => Promise<T>): Promise<T | null> {
  if (running[kind]) return Promise.resolve(null);
  const work = start();
  const settled = work.then(() => undefined, () => undefined);
  running[kind] = settled;
  void settled.then(() => {
    if (running[kind] === settled) running[kind] = null;
  });
  return Promise.race([work.catch(() => null), new Promise<null>((resolve) => setTimeout(() => resolve(null), CAPTURE_DEADLINE_MS))]);
}

/** Every display at its full pixel size, or null when the system gave no picture (no Screen Recording grant on macOS) or none in time. */
export async function captureScreens(displays: readonly Display[]): Promise<ScreenShot[] | null> {
  const width = Math.max(...displays.map((display) => Math.round(display.bounds.width * display.scaleFactor)));
  const height = Math.max(...displays.map((display) => Math.round(display.bounds.height * display.scaleFactor)));
  const sources = await bounded("screen", () => desktopCapturer.getSources({ types: ["screen"], thumbnailSize: { width, height } }));
  if (!sources) return null;
  const shots: ScreenShot[] = [];
  for (const display of displays) {
    const source = sources.find((candidate) => candidate.display_id === String(display.id));
    if (source && !source.thumbnail.isEmpty()) shots.push({ dip: display.bounds, image: source.thumbnail, scaleFactor: display.scaleFactor });
  }
  return shots.length > 0 ? shots : null;
}

/** `image` made no longer than `longest` pixels on its long edge. */
function toLongEdge(image: NativeImage, longest: number): NativeImage {
  const { width, height } = image.getSize();
  const longEdge = Math.max(width, height);
  return longEdge > longest ? image.resize({ width: Math.round((width * longest) / longEdge), height: Math.round((height * longest) / longEdge), quality: "best" }) : image;
}

/** A picture `hide app screenshot` keeps (`act/shots.ts`), with its pixels as taken, before the JPEG. */
function keptPicture(image: NativeImage, area: AdRect): Picture {
  const { width, height } = image.getSize();
  return { jpeg: image.toJPEG(JPEG_QUALITY), width, height, area, bitmap: image.toBitmap() };
}

/** The picture scaled to the long edge, as the bundle carries it, of `area` (in the bundle's unit). */
function toImage(image: NativeImage, shown: Rect, source: AskImage["source"], takenAt: number, complete: boolean): AskImage {
  const scaled = toLongEdge(image, ASK_LIMITS.imageLongEdge);
  const size = scaled.getSize();
  return {
    mime: "image/jpeg",
    data: scaled.toJPEG(JPEG_QUALITY).toString("base64"),
    width: size.width,
    height: size.height,
    area: [Math.round(shown.x), Math.round(shown.y), Math.round(shown.width), Math.round(shown.height)],
    scale: Math.round((size.width / shown.width) * 1000) / 1000,
    source,
    takenAt,
    complete,
  };
}

/**
 * The part of the press-time screen under `dip`, from the display that holds
 * most of it; `complete` is false when that display shows only part of it.
 * Null when no display shows any of it.
 */
export function cropShot(shots: readonly ScreenShot[], dip: Rectangle, coords: Coords, takenAt: number): AskImage | null {
  let best: { shot: ScreenShot; part: Rectangle } | null = null;
  for (const shot of shots) {
    const part = intersect(shot.dip, dip);
    if (part && (!best || area(part) > area(best.part))) best = { shot, part };
  }
  if (!best) return null;
  const { shot, part } = best;
  // A thumbnail may be scaled to fit the largest display's box, so its own size says how many pixels a DIP is.
  const scale = shot.image.getSize().width / shot.dip.width;
  const pixels = { x: Math.round((part.x - shot.dip.x) * scale), y: Math.round((part.y - shot.dip.y) * scale), width: Math.round(part.width * scale), height: Math.round(part.height * scale) };
  if (pixels.width < 1 || pixels.height < 1) return null;
  // A display smaller than the largest one comes enlarged; its part goes back to the display's own pixels, which hold all its detail.
  const own = { width: Math.round(part.width * shot.scaleFactor), height: Math.round(part.height * shot.scaleFactor) };
  const cropped = shot.image.crop(pixels);
  const image = pixels.width > own.width + 1 ? cropped.resize({ ...own, quality: "best" }) : cropped;
  return toImage(image, coords.toNative(part), "screen", takenAt, area(part) >= area(dip) - 1);
}

/** Each window's own picture, keyed by its macOS or Windows window number, each at most the bundle's long edge. */
export type WindowPictures = Map<number, NativeImage>;
/** Each window's app icon, keyed as its picture is; a window the system gave none for has none. */
export type WindowIcons = Map<number, NativeImage>;

/** An app icon's pixels: twice the size the small window draws it at. */
const ICON_PIXELS = 32;

/**
 * A macOS app bundle's own icon, drawn off the app's thread. Electron's `getFileIcon` answers the system's blank app
 * icon for every bundle there (seen 2026-12-16), so the system's thumbnail of the bundle, which is its icon, is taken.
 */
export function macAppIcon(bundle: string): Promise<NativeImage> {
  return nativeImage.createThumbnailFromPath(bundle, { width: ICON_PIXELS * 2, height: ICON_PIXELS * 2 });
}

/** An app icon as the PNG `data:` URL the small window draws. */
export function iconUrl(icon: NativeImage): string {
  return icon.resize({ width: ICON_PIXELS, height: ICON_PIXELS, quality: "best" }).toDataURL();
}

/**
 * Every window's own picture, taken at the press in one capture: a window
 * clicked later is attached as it was drawn then, with nothing that stood in
 * front of it. On Windows its app's icon comes with it; on macOS drawing
 * every app's icon held the app for 0.22 s as the capture ended, after the
 * pick too, and a press in that time came late (measured 2026-12-16), so the
 * one picked is asked for by itself there (`AskHostDeps.appIcon`). Null when
 * the system gave none (no grant, no answer in time).
 */
export async function captureWindowPictures(): Promise<{ pictures: WindowPictures; icons: WindowIcons } | null> {
  const edge = ASK_LIMITS.imageLongEdge;
  const sources = await bounded("window", () => desktopCapturer.getSources({ types: ["window"], thumbnailSize: { width: edge, height: edge }, fetchWindowIcons: process.platform === "win32" }));
  if (!sources) return null;
  const pictures: WindowPictures = new Map();
  const icons: WindowIcons = new Map();
  for (const source of sources) {
    const number = Number(/^window:(\d+):/.exec(source.id)?.[1]);
    if (!Number.isFinite(number)) continue;
    if (!source.thumbnail.isEmpty()) pictures.set(number, source.thumbnail);
    if (source.appIcon && !source.appIcon.isEmpty()) icons.set(number, source.appIcon);
  }
  return { pictures, icons };
}

/** The system's number in agent-desktop's window id, `w-<n>`; NaN for another shape. */
export function windowNumber(id: string): number {
  return Number(/^w-(\d+)$/.exec(id)?.[1]);
}

/**
 * The picture of `window` (agent-desktop's id and listed bounds), cut to
 * `frame`, what a person sees of it, and, for an element pick, further to
 * `element`'s bounds; never larger than the window's own `pixelsPerUnit`
 * pixels; null when the press took none of it or the element shows none of
 * it. On Windows the system's picture is of the listed bounds, invisible
 * resize border included, so the cut keeps the picture and the bundle's
 * positions on the same pixels. The picture is the window alone as drawn at
 * the press, so nothing that stood in front of it is in an element's cut.
 */
export function windowImage(pictures: WindowPictures | null, window: { id: string; bounds?: AdRect }, frame: AdRect, pixelsPerUnit: number, takenAt: number, element?: AdRect): AskImage | null {
  const cut = windowCut(pictures, window, frame, pixelsPerUnit, element);
  return cut && toImage(cut.image, cut.shown, "window", takenAt, element ? area(cut.shown) >= area(element) - 1 : true);
}

/** The pointer's label's picture of `window` (`pick.js`): `windowImage`'s cut at `height` pixels tall, as a JPEG `data:` URL; null when the press took none of it. */
export function windowThumb(pictures: WindowPictures | null, window: { id: string; bounds?: AdRect }, frame: AdRect, pixelsPerUnit: number, height: number): string | null {
  const cut = windowCut(pictures, window, frame, pixelsPerUnit);
  if (!cut) return null;
  const image = cut.image.getSize().height > height ? cut.image.resize({ height, quality: "good" }) : cut.image;
  return `data:image/jpeg;base64,${image.toJPEG(JPEG_QUALITY).toString("base64")}`;
}

/** `windowImage`'s cut of the window's picture, at its own pixels and not yet scaled to the long edge, and the part of the screen it shows. */
function windowCut(pictures: WindowPictures | null, window: { id: string; bounds?: AdRect }, frame: AdRect, pixelsPerUnit: number, element?: AdRect): { image: NativeImage; shown: Rect } | null {
  const number = windowNumber(window.id);
  const picture = Number.isFinite(number) ? pictures?.get(number) : undefined;
  if (!picture) return null;
  const listed = window.bounds ?? frame;
  const visible = intersect(listed, frame) ?? listed;
  const shown = element ? intersect(visible, element) : visible;
  if (!shown) return null;
  const size = picture.getSize();
  const scale = size.width / listed.width;
  const x = Math.max(0, Math.round((shown.x - listed.x) * scale));
  const y = Math.max(0, Math.round((shown.y - listed.y) * scale));
  const pixels = { x, y, width: Math.min(size.width - x, Math.round(shown.width * scale)), height: Math.min(size.height - y, Math.round(shown.height * scale)) };
  if (pixels.width < 1 || pixels.height < 1) return null;
  const cut = pixels.x > 0 || pixels.y > 0 || pixels.width < size.width || pixels.height < size.height ? picture.crop(pixels) : picture;
  // A small window comes enlarged to the capture's box; it goes back to its own pixels, which hold all its detail.
  const own = { width: Math.max(1, Math.round(shown.width * pixelsPerUnit)), height: Math.max(1, Math.round(shown.height * pixelsPerUnit)) };
  return { image: pixels.width > own.width + 1 ? cut.resize({ ...own, quality: "best" }) : cut, shown };
}

/**
 * A fresh picture of one window alone, as `hide app screenshot` keeps it
 * (`act/shots.ts`): the same capture a pick takes, of `window`'s listed
 * bounds, at most the bundle's long edge and the window's own pixels; null
 * when the system gave none.
 */
export async function windowPicture(window: { id: string; bounds: AdRect }, pixelsPerUnit: number): Promise<Picture | null> {
  const taken = await captureWindowPictures();
  const cut = windowCut(taken?.pictures ?? null, window, window.bounds, pixelsPerUnit);
  if (!cut) return null;
  const { x, y, width, height } = cut.shown;
  return keptPicture(toLongEdge(cut.image, ASK_LIMITS.imageLongEdge), { x: Math.round(x), y: Math.round(y), width: Math.round(width), height: Math.round(height) });
}

/**
 * The picture the screen reader saved of one window (`agent-desktop
 * screenshot --window-id`), as `hide app screenshot` keeps it, at most the
 * bundle's long edge and the window's own pixels. It takes about 0.8 s
 * where a capture of every window takes 3.4 s (Windows 11, measured
 * 2026-12-16). Where it stands is told by its size alone, exactly: on macOS
 * the frame at the display's pixels; on Windows the frame less the
 * invisible resize border the system keeps left, right and below it, as
 * wide on each of the three (9 px at 150%, measured). Null when the file is
 * no picture or of any other size, which the frame would not map.
 */
export function readerPicture(file: string, frame: AdRect, pixelsPerUnit: number, platform: NodeJS.Platform = process.platform): Picture | null {
  const image = nativeImage.createFromPath(file);
  if (image.isEmpty()) return null;
  const size = image.getSize();
  const area = readerArea(size, frame, pixelsPerUnit, platform);
  if (!area) return null;
  return keptPicture(toLongEdge(image, Math.min(ASK_LIMITS.imageLongEdge, Math.max(area.width, area.height) * pixelsPerUnit)), area);
}

/** The part of the screen a reader's picture of `size` pixels shows of a window of `frame`, as `readerPicture` tells it, or null. */
export function readerArea(size: { width: number; height: number }, frame: AdRect, pixelsPerUnit: number, platform: NodeJS.Platform): AdRect | null {
  if (platform !== "win32") {
    const wide = Math.round(frame.width * pixelsPerUnit), high = Math.round(frame.height * pixelsPerUnit);
    return Math.abs(size.width - wide) <= 1 && Math.abs(size.height - high) <= 1 ? { ...frame } : null;
  }
  const side = (frame.width - size.width) / 2;
  const below = frame.height - size.height;
  if (!(side >= 0 && Number.isInteger(side) && side === below)) return null;
  return { x: frame.x + side, y: frame.y, width: size.width, height: size.height };
}

/**
 * macOS: the system's capture of one window alone (`screencapture -l<n> -o`,
 * no shadow), as `hide app screenshot` keeps it and as a click at a place is
 * held to (`act/held.ts`): at the window's own pixels, mapped by its size as
 * the reader's picture is (`readerPicture`). It took about 0.07 s where the
 * app's capture of every window took 0.5 to 1.2 s, the same pixels each time
 * for a window that did not change (16 windows open, measured 2026-12-17),
 * and asks for nothing beyond Screen Recording, which any picture needs. One
 * capture at a time, its file removed as it is read; null when it gave none.
 */
export class MacWindowCapture {
  private readonly child = new SerialChild();
  private seq = 0;

  constructor(private readonly dir: string) {}

  async take(window: { id: string; bounds: AdRect }, pixelsPerUnit: number): Promise<Picture | null> {
    const number = windowNumber(window.id);
    if (!Number.isFinite(number)) return null;
    fs.mkdirSync(this.dir, { recursive: true, mode: 0o700 });
    this.seq += 1;
    const file = path.join(this.dir, `window-${this.seq}.png`);
    try {
      const result = await this.child.run("/usr/sbin/screencapture", ["-x", "-o", `-l${number}`, "-t", "png", file], CAPTURE_DEADLINE_MS, () => ({ PATH: "/usr/bin:/bin" })).catch(() => null);
      return result?.code === 0 && !result.timedOut ? readerPicture(file, window.bounds, pixelsPerUnit, "darwin") : null;
    } finally {
      fs.rmSync(file, { force: true });
    }
  }

  stop(): Promise<void> {
    return this.child.stop();
  }
}
