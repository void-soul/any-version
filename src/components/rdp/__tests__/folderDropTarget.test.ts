import { describe, expect, it } from "vitest";
import { pickDeepestFolderCollision } from "../ConnectionTree";

const collisions = (...ids: string[]) => ids.map((id) => ({ id }));

describe("文件夹放置目标优先级", () => {
  it("父目录包住子目录时优先命中路径最深的一层", () => {
    const picked = pickDeepestFolderCollision(collisions(
      "folder-drop:QD",
      "folder-drop:QD/SSH",
      "connection:demo",
    ));
    expect(picked?.id).toBe("folder-drop:QD/SSH");
  });

  it("同深度的多个目录保留碰撞检测原本的顺序", () => {
    const picked = pickDeepestFolderCollision(collisions(
      "folder-drop:GLD",
      "folder-drop:QD",
    ));
    expect(picked?.id).toBe("folder-drop:GLD");
  });

  it("没有目录命中时返回 null", () => {
    expect(pickDeepestFolderCollision(collisions("tree-root", "connection:demo"))).toBeNull();
  });
});
