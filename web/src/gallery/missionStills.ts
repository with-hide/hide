// The kept page pictures of the gallery's `scene=mission&state=stills`
// (mission-136, Doop page `미션 노드 결과물 미리보기 (12-06)`, frame ②, its large
// picture made a gallery by the operator): the
// finished mission's done nodes, each with the Views of one case, and a reader
// that hands drawn pictures in by their names. Nothing leaves this scene.
import type { StillReader, StillSource } from "../pageStills";
import type { LinkedView, Mission, SnapshotRest } from "../snapshot";
import compare from "./mission-still-compare.svg?url";
import crops from "./mission-still-crops.svg?url";
import list from "./mission-still-list.svg?url";

/** A kept picture's name as the core writes it: 32 lowercase hex characters. */
const still = (n: number) => n.toString(16).padStart(32, "0");

/** The picture each name draws; a name missing here is refused, as one the core no longer keeps. */
const PICTURES: Record<string, string> = {
  [still(1)]: list,
  [still(2)]: compare,
  [still(3)]: compare,
  [still(4)]: crops,
  [still(5)]: compare,
  [still(6)]: crops,
  [still(7)]: crops,
  [still(8)]: compare,
  [still(9)]: crops,
  [still(10)]: compare,
  [still(11)]: compare,
  [still(13)]: list,
  [still(14)]: crops,
  [still(15)]: compare,
};

export const galleryStills: StillReader = async (name) => {
  const url = PICTURES[name];
  if (!url) throw new Error("not_found");
  return (await fetch(url)).blob();
};

/** The scene's source: its drawn pictures, always readable since nothing crosses a link. */
export const GALLERY_STILLS: StillSource = { read: galleryStills, useLive: () => true };

function view(node: string, at: number, kind: LinkedView["kind"], label: string, extra: Partial<LinkedView> = {}): LinkedView {
  return { device_id: "local", checkout_path: "/repo", display_id: `d-${node}-${at}`, view: `${node}-${at}`, kind, label, by: "worker", ...extra };
}

/** Each case on a done node of the finished mission, its Views oldest first as the core sends them. */
const CASES: Record<string, (key: string) => LinkedView[]> = {
  // A: one page, one thumbnail.
  screen: (key) => [view(key, 1, "browser", "esc · 3x 비교", { still: still(1) })],
  // Frame ①: the same name opened three times, then the comparison last.
  api: (key) => [
    view(key, 1, "browser", "index.html", { still: still(2) }),
    view(key, 2, "browser", "index.html", { still: still(3) }),
    view(key, 3, "browser", "index.html", { still: still(4) }),
    view(key, 4, "browser", "봇 타일과 답장 줄 대조", { still: still(5) }),
  ],
  // C: nine pages and a document, two names repeating, the eighth closed and the seventh not looked at yet: seven thumbnails and `외 2`.
  "fix-1487": (key) => [
    view(key, 1, "browser", "esc-order", { still: still(13) }),
    view(key, 2, "browser", "badge-crop", { still: still(14) }),
    view(key, 3, "browser", "tile-gap", { still: still(15) }),
    view(key, 4, "browser", "ring-compare", { still: still(6) }),
    view(key, 5, "browser", "ring-compare", { still: still(7) }),
    view(key, 6, "browser", "radius-compare", { still: still(8) }),
    view(key, 7, "browser", "cut-compare", { still: still(9), unseen: true }),
    view(key, 8, "browser", "gap-compare", { still: still(10), closed: true }),
    view(key, 9, "file", "notes.md"),
    view(key, 10, "browser", "봇 얼굴 배지: 진짜 구멍 (3x)", { still: still(11) }),
  ],
  // B is the research node's two documents as the done state has them. D: a page closed before it drew, and one whose picture is no longer kept.
  together: (key) => [
    view(key, 1, "browser", "휴대폰 봇 탭 · mission-124 phone", { closed: true }),
    view(key, 2, "browser", "검증 요약", { still: still(12) }),
  ],
};

/** The finished mission with each case's Views on its done nodes. */
export function withStills(fixture: { mission: Mission; rest: SnapshotRest }): { mission: Mission; rest: SnapshotRest } {
  for (const node of fixture.mission.nodes) {
    const views = CASES[node.key];
    if (views) node.views = views(node.key);
  }
  return fixture;
}
