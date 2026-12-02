import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { directWords } from "./directDevice";
import { initializeInterfaceI18n } from "./i18n/instance";
import type { Device } from "./snapshot";

const korean = initializeInterfaceI18n("ko").getFixedT(null, "translation");

// What each part says for being off on a device reached over a login alone (docs/ui-behavior/devices.md, Device rail).
describe("the words of a device reached over SSH or WSL alone", () => {
  beforeEach(() => vi.stubGlobal("navigator", { platform: "MacIntel", userAgent: "" }));
  afterEach(() => vi.unstubAllGlobals());
  const devices = (over: object) => [{ id: "core", kind: "local", label: null, host: { platform: "macos aarch64" } }, { id: "box", kind: "remote", label: "build-box", ssh_alias: "box", host: { platform: "linux x86_64" }, ...over }] as unknown as Device[];

  it("says why each row is off and where its missions and usage are", () => {
    expect(directWords(devices({}), "box", korean)).toEqual({
      desk: ["SSH 연결 기기에서는 Hide Bot을 쓸 수 없어요", "서버로 연결하면 build-box에서 쓸 수 있어요"],
      automations: ["SSH 연결 기기에서는 자동화를 쓸 수 없어요", "서버로 연결하면 build-box에서 쓸 수 있어요"],
      missions: ["SSH 연결 기기에서는 미션 화면을 쓸 수 없어요", "build-box의 미션은 이 Mac의 미션 화면에 있어요"],
      usage: ["이 Mac 계정의 사용량이에요", "이 Mac 타일에서 볼 수 있어요"],
      settings: "이 Mac 설정",
    });
  });

  it("names no way to a server for a Windows device, which the button does not switch", () => {
    expect(directWords(devices({ host: { platform: "windows x86_64" } }), "box", korean)?.automations).toEqual(["SSH 연결 기기에서는 자동화를 쓸 수 없어요"]);
  });

  it("is none for this core's own machine and for a computer with a Hide of its own", () => {
    expect(directWords(devices({}), "core", korean)).toBeNull();
    expect(directWords(devices({ peer_key: "k" }), "box", korean)).toBeNull();
  });
});
