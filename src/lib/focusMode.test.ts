import { describe, expect, test } from "bun:test";
import { lockReason } from "./focusMode.js";

describe("lockReason", () => {
  test("free only when phx is the one window and it is fullscreen", () => {
    expect(lockReason(1, { windows: [1], fullscreen: true })).toBeUndefined();
  });

  test("any other window locks, even with phx fullscreen", () => {
    expect(lockReason(1, { windows: [1, 2], fullscreen: true })).toBe("feche a outra janela");
    expect(lockReason(1, { windows: [2, 1, 3], fullscreen: true })).toBe("feche as outras 2 janelas");
  });

  test("leaving fullscreen locks", () => {
    expect(lockReason(1, { windows: [1], fullscreen: false })).toBe("volte o phx para a tela cheia");
  });

  test("locks when it cannot tell", () => {
    expect(lockReason(1, undefined)).toBeDefined();
    expect(lockReason(1, { windows: [], fullscreen: false })).toBeDefined();
  });
});
