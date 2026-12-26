// The Overview's 모아보기 (docs/ui-behavior/dashboard.md) over invented pages:
// each group with its tiles, and the states a tile can be in. The pictures
// are the mission scene's drawn ones; nothing here is anyone's page.
import type { Dashboard, DashboardPage } from "../generated/snapshot";

const still = (n: number) => n.toString(16).padStart(32, "0");
const HOUR = 3_600_000;

function page(id: number, given: Partial<DashboardPage> & Pick<DashboardPage, "label" | "group" | "kind">, now: number): DashboardPage {
  return { id: `page-${id}`, device_id: "local", checkout_path: "/work/hide", served: false, state: "plain", at_unix_ms: now - id * HOUR, stays: true, ...given };
}

export function gatheredWorld(now: number, state: "groups" | "states" | "empty"): Dashboard {
  if (state === "empty") return { pages: [], answers: [] };
  const server = { kind: "address", served: true } as const;
  const yesterday = new Date(now - 24 * HOUR);
  yesterday.setHours(23, 10, 0, 0);
  if (state === "states") {
    return {
      answers: [],
      pages: [
        page(1, { ...server, group: "pinned", label: "localhost:3000", state: "on", still: still(1), name: "쇼핑몰" }, now),
        page(2, { ...server, group: "pinned", label: "localhost:3000", state: "off", stopped_unix_ms: yesterday.getTime(), still: still(1), name: "쇼핑몰" }, now),
        page(3, { ...server, group: "pinned", label: "localhost:4321", state: "off", name: "블로그 미리보기" }, now),
        page(4, { kind: "file", group: "pinned", label: "invest.html", state: "missing", still: still(2), name: "내 투자" }, now),
        page(5, { kind: "address", group: "pinned", label: "grafana.example.com/d/orders-and-payments-overview", title: "주문과 결제를 한 화면에서 보는 아주 긴 이름의 대시보드", stays: false, checkout_path: undefined }, now),
      ],
    };
  }
  return {
    answers: [],
    pages: [
      page(1, { kind: "file", group: "pinned", label: "invest.html", still: still(2), name: "내 투자" }, now),
      page(2, { ...server, group: "pinned", label: "localhost:8080", state: "on", still: still(1), name: "서버 상태" }, now),
      page(3, { kind: "outside", group: "pinned", label: "today.html", still: still(4), name: "오늘 일정" }, now),
      page(4, { ...server, group: "server", label: "localhost:3000", state: "on", still: still(1) }, now),
      page(5, { ...server, group: "server", label: "localhost:5173", state: "on", checkout_path: "/work/billing-api", still: still(3) }, now),
      page(6, { ...server, group: "server", label: "localhost:4321", state: "on", checkout_path: "/work/billing-api" }, now),
      ...["주문 화면 시안", "첫 화면 속도 비교", "회의 발표 자료", "11월 지출 정리", "검색 결과 정리", "온보딩 순서"].map((title, index) => page(7 + index, { kind: "file", group: "made", label: `page-${index}.html`, title, at_unix_ms: now - (index * 9 + 1) * HOUR, ...(index === 3 ? {} : { still: still([2, 3, 4, 0, 6, 11][index]!) }) }, now)),
    ],
  };
}
