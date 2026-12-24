import { describe, expect, it } from "vitest";
import { parseOpenRequest } from "../openTask";

describe("parseOpenRequest", () => {
  it("取出刚发出的任务 id，id 中可含冒号", () => {
    expect(parseOpenRequest("1000:task-1", 1500)).toBe("task-1");
    expect(parseOpenRequest("1000:a:b", 1500)).toBe("a:b");
  });

  it("忽略过期或格式不对的请求", () => {
    expect(parseOpenRequest("1000:task-1", 1000 + 60_001)).toBeNull();
    for (const raw of [null, "", "task-1", ":task-1", "1000:", "x:task-1"]) {
      expect(parseOpenRequest(raw, 1000)).toBeNull();
    }
  });
});
