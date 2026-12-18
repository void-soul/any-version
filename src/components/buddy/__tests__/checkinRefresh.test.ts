import type { TFunction } from "i18next";
import { describe, expect, it, vi } from "vitest";
import type { BuddyAccount } from "../BuddyPanel.model";
import {
  buddyCheckinMessageKey,
  checkinCredit,
  mergeBuddyAccounts,
  normalizeBuddyPlatform,
  queryCheckinAccounts,
} from "../checkinRefresh";
import { applyRefreshedAccounts } from "../useBuddyCheckinRefresh";
import { buddyCheckinTargetResult, notifyBuddyCheckin } from "../useBuddyManualActions";

const account = (id: string, platform: string, email = id): BuddyAccount => ({
  id,
  platform,
  email,
  accessToken: `token-${id}`,
  createdAt: 1,
  lastUsed: 2,
});

const translate = ((key: string, options?: { credit?: number }) =>
  options?.credit === undefined ? key : `${key}:${options.credit}`) as unknown as TFunction;

describe("check-in response feedback", () => {
  it("normalizes CN platform aliases before matching accounts", () => {
    expect(normalizeBuddyPlatform("workbuddy")).toBe("workbuddy");
    expect(normalizeBuddyPlatform("codebuddy-cn")).toBe("codebuddy-cn");
    expect(normalizeBuddyPlatform(" codebuddy_cn ")).toBe("codebuddy-cn");
  });

  it("reads credits from either the top level or the reward object", () => {
    expect(checkinCredit({ credit: 5 })).toBe(5);
    expect(checkinCredit({ reward: { credit: "7" } })).toBe(7);
    expect(checkinCredit({ credit: 0, reward: { credit: 3 } })).toBe(3);
    expect(checkinCredit({ reward: "no object" })).toBe(0);
  });

  it("shows credits only on successful responses", () => {
    expect(buddyCheckinMessageKey({ success: true, credit: 4 })).toBe("successWithCredit");
    expect(buddyCheckinMessageKey({ success: true })).toBe("success");
    expect(buddyCheckinMessageKey({ already: true, credit: 2 })).toBe("alreadyWithCredit");
    expect(buddyCheckinMessageKey({ success: true, inactive: true, credit: 2 })).toBe("inactive");
    expect(buddyCheckinMessageKey({ success: false, message: "boom" })).toBe("failed");
  });

  it("renders success, already and failure messages from the response", () => {
    const showMsg = vi.fn();
    notifyBuddyCheckin({ success: true, credit: 6 }, showMsg, translate);
    expect(showMsg).toHaveBeenCalledWith(true, "buddy.manualCheckin.successWithCredit:6");
    notifyBuddyCheckin({ already: true, credit: 2 }, showMsg, translate);
    expect(showMsg).toHaveBeenCalledWith(true, "buddy.manualCheckin.alreadyWithCredit:2");
    notifyBuddyCheckin({ success: false, message: "boom" }, showMsg, translate);
    expect(showMsg).toHaveBeenCalledWith(false, "boom");
    notifyBuddyCheckin({ inactive: true }, showMsg, translate);
    expect(showMsg).toHaveBeenCalledWith(false, "buddy.manualCheckin.inactive");
  });

  it("includes account identity in the refresh callback result", () => {
    expect(buddyCheckinTargetResult({ success: true, credit: 3 }, "cn-1", "codebuddy_cn")).toEqual({
      success: true,
      credit: 3,
      accountId: "cn-1",
      platform: "codebuddy_cn",
    });
  });

  it("merges a successful account by platform alias without dropping other rows", () => {
    const current = [account("cn-1", "codebuddy-cn", "old@example.com"), account("wb-1", "workbuddy")];
    const next = mergeBuddyAccounts(current, [
      account("cn-1", "codebuddy_cn", "new@example.com"),
      account("wb-2", "workbuddy"),
    ]);
    expect(next.map(a => a.id)).toEqual(["cn-1", "wb-1", "wb-2"]);
    expect(next[0].email).toBe("new@example.com");
    expect(current[0].email).toBe("old@example.com");
  });
});

describe("targeted account refresh", () => {
  it("queries each successful account once and keeps the platform spelling", async () => {
    const invokeImpl = vi.fn(async (_command: string, args?: Record<string, unknown>) => {
      const accountId = args?.accountId as string;
      if (accountId === "bad") throw new Error("offline");
      return account(accountId, "codebuddy_cn");
    });
    const refreshed = await queryCheckinAccounts([
      { accountId: "cn-1", platform: "codebuddy_cn" },
      { accountId: "cn-1", platform: "codebuddy-cn" },
      { accountId: "bad", platform: "codebuddy_cn" },
    ], invokeImpl);
    expect(refreshed.map(a => a.id)).toEqual(["cn-1"]);
    expect(invokeImpl).toHaveBeenCalledTimes(2);
    expect(invokeImpl).toHaveBeenCalledWith("buddy_query_usage", {
      platform: "codebuddy_cn",
      accountId: "cn-1",
    });
  });

  it("merges queried accounts into both snapshots and the active panel", async () => {
    const wb = account("wb-1", "workbuddy", "wb@example.com");
    const cn = account("cn-1", "codebuddy_cn", "cn@example.com");
    const setWbAccounts = vi.fn();
    const setManualAccounts = vi.fn();
    const onAccountsSynced = vi.fn();
    const loadGrowth = vi.fn().mockResolvedValue(undefined);
    await applyRefreshedAccounts({
      updated: [wb, cn],
      setWbAccounts,
      setManualAccounts,
      onAccountsSynced,
      loadGrowth,
      growthTargetId: "wb-1",
    });
    expect(setWbAccounts.mock.calls[0][0]([])).toEqual([wb]);
    expect(setManualAccounts.mock.calls[0][0]([])).toEqual([wb, cn]);
    expect(onAccountsSynced).toHaveBeenCalledWith([wb, cn]);
    expect(loadGrowth).toHaveBeenCalledWith("wb-1", true);
  });

  it("does not refresh growth when the successful account is not the growth target", async () => {
    const setWbAccounts = vi.fn();
    const setManualAccounts = vi.fn();
    const onAccountsSynced = vi.fn();
    const loadGrowth = vi.fn().mockResolvedValue(undefined);
    await applyRefreshedAccounts({
      updated: [account("wb-2", "workbuddy")],
      setWbAccounts,
      setManualAccounts,
      onAccountsSynced,
      loadGrowth,
      growthTargetId: "wb-1",
    });
    expect(onAccountsSynced).toHaveBeenCalledTimes(1);
    expect(loadGrowth).not.toHaveBeenCalled();
  });
});
