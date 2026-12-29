import { describe, expect, test } from "bun:test";
import { youtube } from "./youtube";

describe("youtube", () => {
  test("reads the usual shapes of a video link", () => {
    for (const link of ["https://www.youtube.com/watch?v=jNQXAC9IVRw", "https://youtu.be/jNQXAC9IVRw?si=x", "https://m.youtube.com/shorts/jNQXAC9IVRw", "https://www.youtube.com/live/jNQXAC9IVRw"])
      expect(youtube(link)).toEqual({ id: "jNQXAC9IVRw", start: 0 });
  });

  test("keeps the start time", () => {
    expect(youtube("https://youtu.be/jNQXAC9IVRw?t=1h2m3s")?.start).toBe(3723);
    expect(youtube("https://www.youtube.com/watch?v=jNQXAC9IVRw&t=90")?.start).toBe(90);
  });

  test("leaves every other link alone", () => {
    for (const link of ["https://www.youtube.com/", "https://www.youtube.com/results?search_query=a", "https://youtube.com.evil.example/watch?v=jNQXAC9IVRw", "javascript:alert(1)", "/library?book=a"])
      expect(youtube(link)).toBeUndefined();
  });
});
