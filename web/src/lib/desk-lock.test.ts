import { describe, expect, test } from "bun:test";
import { lockReason } from "../../electron/focus.cjs";

describe("the window's focus lock", () => {
  test("free only as the one window, in fullscreen", () => {
    expect(lockReason(1, { windows: [1], fullscreen: true })).toBeUndefined();
    expect(lockReason(1, { windows: [1, 2], fullscreen: true })).toBe("feche a outra janela");
    expect(lockReason(1, { windows: [1], fullscreen: false })).toBe("volte o phx para a tela cheia");
    expect(lockReason(1, undefined)).toBeDefined();
  });
});
