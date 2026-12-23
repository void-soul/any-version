import { describe, expect, it } from "vitest";
import { accountQuota } from "../accountQuota";
import { accountsUsageStale } from "../usageFreshness";

const raw = (...remains: number[]) => ({
  userResource: { data: { Response: { Data: { Accounts: remains.map((remain) => ({
    PackageName: "礼包", PackageCode: "p1", CapacityRemain: remain, Capacity: 100, CycleEndTime: "2030-01-01T00:00:00Z",
  })) } } } },
});

describe("accountQuota", () => {
  it("同一礼包合并展示，原始段保留", () => {
    const quota = accountQuota({ quotaRaw: raw(30, 20) });
    expect(quota.summary).toMatchObject({ remain: 50, total: 200, hasData: true });
    expect(quota.segments).toHaveLength(2);
    expect(quota.mergedSegments).toHaveLength(1);
  });

  it("同一份原始数据复用结果，刷新后的新数据重新解析", () => {
    const quotaRaw = raw(30);
    expect(accountQuota({ quotaRaw })).toBe(accountQuota({ quotaRaw }));
    expect(accountQuota({ quotaRaw: raw(10) }).summary.remain).toBe(10);
  });

  it("没有额度数据时返回空结果", () => {
    expect(accountQuota({ quotaRaw: null }).summary.hasData).toBe(false);
    expect(accountQuota({}).mergedSegments).toEqual([]);
  });
});

describe("accountsUsageStale", () => {
  const now = 1_800_000_000_000;
  const at = (usageUpdatedAt: number | null) => ({ usageUpdatedAt });
  it("超过 10 分钟或从未查询才算陈旧，秒与历史毫秒值同样判定", () => {
    expect(accountsUsageStale([at(null)], now)).toBe(true);
    expect(accountsUsageStale([at(now / 1000 - 60)], now)).toBe(false);
    expect(accountsUsageStale([at(now / 1000 - 601)], now)).toBe(true);
    expect(accountsUsageStale([at(now - 60_000)], now)).toBe(false);
    expect(accountsUsageStale([at(now - 601_000)], now)).toBe(true);
  });
});
