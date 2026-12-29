import { afterEach, describe, expect, test } from "bun:test";
import { FREE_KEY_LIMIT, freeDailyLimit, freeWarnAt } from "../lib/freeQuota.js";
import { activeFreeKey } from "./sandbase.js";

const saved = process.env.SANDBASE_API_KEY_B;
afterEach(() => {
  if (saved === undefined) delete process.env.SANDBASE_API_KEY_B;
  else process.env.SANDBASE_API_KEY_B = saved;
});

describe("free keys as one pool", () => {
  test("with key B: A for the first 200 requests, then B; the cap is 400", () => {
    process.env.SANDBASE_API_KEY_B = "key-b";
    expect(activeFreeKey("key-a", 0)).toBe("key-a");
    expect(activeFreeKey("key-a", FREE_KEY_LIMIT - 1)).toBe("key-a");
    expect(activeFreeKey("key-a", FREE_KEY_LIMIT)).toBe("key-b");
    expect(freeDailyLimit()).toBe(400);
    expect(freeWarnAt()).toBe(320);
  });
});
