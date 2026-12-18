import { describe, expect, it } from "vitest";
import {
  DEFAULT_SAVE_DIR_NAME,
  defaultScreenshotDir,
  defaultScreenshotFileName,
  joinPath,
  parentDirectoryOf,
} from "./savePath";

describe("screenshot save path helpers", () => {
  it("joins directories and names without duplicating separators", () => {
    expect(joinPath("C:\\data", "shot.png")).toBe("C:\\data\\shot.png");
    expect(joinPath("C:\\data\\", "shot.png")).toBe("C:\\data\\shot.png");
    expect(joinPath("", "shot.png")).toBe("shot.png");
  });

  it("resolves the default save directory under the data dir", () => {
    expect(defaultScreenshotDir("C:\\data")).toBe(`C:\\data\\${DEFAULT_SAVE_DIR_NAME}`);
    expect(defaultScreenshotDir("C:\\data\\")).toBe("C:\\data\\Screenshots");
    expect(defaultScreenshotDir("")).toBe(DEFAULT_SAVE_DIR_NAME);
  });

  it("formats the default save-as filename with local time parts", () => {
    const date = new Date(2026, 0, 5, 9, 7, 3);
    expect(defaultScreenshotFileName(date)).toBe("Screenshot_2026-01-05_09-07-03.png");
  });

  it("extracts parent directories for both separators", () => {
    expect(parentDirectoryOf("C:\\data\\Pictures\\shot.png")).toBe("C:\\data\\Pictures");
    expect(parentDirectoryOf("C:/data/Pictures/shot.png")).toBe("C:/data/Pictures");
    expect(parentDirectoryOf("shot.png")).toBe("");
  });
});
