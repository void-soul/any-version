import { describe, expect, it, vi } from "vitest";
import { checkGithubLatestRelease, isNewerVersion, LATEST_RELEASE_API_URL } from "../githubRelease";

function jsonResponse(body: unknown, init: ResponseInit = {}): Response {
  return new Response(JSON.stringify(body), {
    status: 200,
    headers: { "Content-Type": "application/json" },
    ...init,
  });
}

describe("isNewerVersion", () => {
  it("compares semantic core versions numerically", () => {
    expect(isNewerVersion("2.11.12", "2.11.11")).toBe(true);
    expect(isNewerVersion("2.12.0", "2.11.12")).toBe(true);
    expect(isNewerVersion("3.0.0", "2.99.99")).toBe(true);
    expect(isNewerVersion("2.6.0", "2.11.12")).toBe(false);
    expect(isNewerVersion("2.11.12", "2.11.12")).toBe(false);
  });

  it("strips a leading v and tolerates prerelease/build suffixes", () => {
    expect(isNewerVersion("v2.11.13", "2.11.12")).toBe(true);
    expect(isNewerVersion("2.12.0-beta.1", "2.11.12")).toBe(true);
    expect(isNewerVersion("2.11.12", "2.11.12-beta.1")).toBe(true);
    expect(isNewerVersion("2.11.12-beta.1", "2.11.12")).toBe(false);
    expect(isNewerVersion("2.11.12+build.5", "2.11.11")).toBe(true);
  });

  it("treats unparseable versions conservatively", () => {
    expect(isNewerVersion("", "2.11.12")).toBe(false);
    expect(isNewerVersion("nightly", "2.11.12")).toBe(false);
    expect(isNewerVersion("2.11.13", "")).toBe(false);
  });
});

describe("checkGithubLatestRelease", () => {
  it("reports an update when the release is newer", async () => {
    const fetchImpl = vi.fn(async () =>
      jsonResponse({ tag_name: "v2.12.0", body: "changelog" }),
    );
    const result = await checkGithubLatestRelease("2.11.12", { fetchImpl: fetchImpl as unknown as typeof fetch });
    expect(fetchImpl).toHaveBeenCalledWith(
      LATEST_RELEASE_API_URL,
      expect.objectContaining({ headers: { Accept: "application/vnd.github.v3+json" } }),
    );
    expect(result).toEqual({ status: "update", version: "2.12.0", body: "changelog" });
  });

  it("reports latest when the release is older or equal", async () => {
    const older = await checkGithubLatestRelease("2.11.12", {
      fetchImpl: (async () => jsonResponse({ tag_name: "v2.6.0" })) as unknown as typeof fetch,
    });
    expect(older).toEqual({ status: "latest" });

    const same = await checkGithubLatestRelease("2.11.12", {
      fetchImpl: (async () => jsonResponse({ tag_name: "v2.11.12" })) as unknown as typeof fetch,
    });
    expect(same).toEqual({ status: "latest" });
  });

  it("maps rate limiting, http errors and invalid payloads", async () => {
    const limited = await checkGithubLatestRelease("2.11.12", {
      fetchImpl: (async () =>
        new Response("{}", { status: 403, headers: { "x-ratelimit-remaining": "0" } })) as unknown as typeof fetch,
    });
    expect(limited).toEqual({ status: "error", code: "rateLimited" });

    const forbidden = await checkGithubLatestRelease("2.11.12", {
      fetchImpl: (async () => new Response("{}", { status: 403 })) as unknown as typeof fetch,
    });
    expect(forbidden).toEqual({ status: "error", code: "http", httpStatus: 403 });

    const missing = await checkGithubLatestRelease("2.11.12", {
      fetchImpl: (async () => new Response("no", { status: 404 })) as unknown as typeof fetch,
    });
    expect(missing).toEqual({ status: "error", code: "http", httpStatus: 404 });

    const invalid = await checkGithubLatestRelease("2.11.12", {
      fetchImpl: (async () => jsonResponse({ tag_name: "" })) as unknown as typeof fetch,
    });
    expect(invalid).toEqual({ status: "error", code: "invalid" });
  });

  it("returns network error on rejection and aborts on timeout", async () => {
    const rejected = await checkGithubLatestRelease("2.11.12", {
      fetchImpl: (async () => {
        throw new Error("offline");
      }) as unknown as typeof fetch,
    });
    expect(rejected).toEqual({ status: "error", code: "network" });

    const hang = vi.fn();
    const abortFetch = ((_url: string, init?: RequestInit) => {
      hang(init);
      return new Promise<Response>((_resolve, reject) => {
        init?.signal?.addEventListener("abort", () => reject(new DOMException("Aborted", "AbortError")));
      });
    }) as unknown as typeof fetch;
    const timedOut = await checkGithubLatestRelease("2.11.12", { fetchImpl: abortFetch, timeoutMs: 10 });
    expect(timedOut).toEqual({ status: "error", code: "network" });
    expect(hang).toHaveBeenCalledTimes(1);
  });
});
