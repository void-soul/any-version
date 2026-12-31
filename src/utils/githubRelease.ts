export const REPO_URL = "https://github.com/void-soul/any-version";
export const REPO_LABEL = REPO_URL.replace(/^https?:\/\//, "");
export const RELEASES_LATEST_URL = `${REPO_URL}/releases/latest`;
export const LATEST_RELEASE_API_URL = "https://api.github.com/repos/void-soul/any-version/releases/latest";

export type GithubReleaseCheck =
  | { status: "update"; version: string; body: string | null }
  | { status: "latest" }
  | { status: "error"; code: "rateLimited" | "http" | "network" | "invalid"; httpStatus?: number };

interface ParsedVersion {
  core: [number, number, number];
  prerelease: boolean;
}

function parseVersion(input: string): ParsedVersion | null {
  const match = /^v?(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?(?:\+[0-9A-Za-z.-]+)?$/i.exec(input.trim());
  if (!match) return null;
  return {
    core: [Number(match[1]), Number(match[2]), Number(match[3])],
    prerelease: Boolean(match[4]),
  };
}

/** 仅当 candidate 严格新于 current（语义化版本）时返回 true；无法解析时保守返回 false。 */
export function isNewerVersion(candidate: string, current: string): boolean {
  const next = parseVersion(candidate);
  const prev = parseVersion(current);
  if (!next || !prev) return false;
  for (let i = 0; i < 3; i++) {
    if (next.core[i] !== prev.core[i]) return next.core[i] > prev.core[i];
  }
  if (next.prerelease !== prev.prerelease) return !next.prerelease;
  return false;
}

export interface GithubReleaseCheckOptions {
  timeoutMs?: number;
  fetchImpl?: typeof fetch;
}

/** 通过 GitHub REST 查询最新公开 Release，与当前版本做语义化比较。 */
export async function checkGithubLatestRelease(
  currentVersion: string,
  options: GithubReleaseCheckOptions = {},
): Promise<GithubReleaseCheck> {
  const timeoutMs = options.timeoutMs ?? 10_000;
  const fetchImpl = options.fetchImpl ?? fetch;
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), timeoutMs);
  try {
    const resp = await fetchImpl(LATEST_RELEASE_API_URL, {
      headers: { Accept: "application/vnd.github.v3+json" },
      signal: controller.signal,
    });
    if (!resp.ok) {
      const limited = (resp.status === 403 || resp.status === 429) && resp.headers.get("x-ratelimit-remaining") === "0";
      return limited
        ? { status: "error", code: "rateLimited" }
        : { status: "error", code: "http", httpStatus: resp.status };
    }
    const data = (await resp.json()) as { tag_name?: unknown; body?: unknown };
    const tag = typeof data.tag_name === "string" ? data.tag_name.replace(/^v/i, "") : "";
    if (!tag) return { status: "error", code: "invalid" };
    if (isNewerVersion(tag, currentVersion)) {
      return { status: "update", version: tag, body: typeof data.body === "string" ? data.body : null };
    }
    return { status: "latest" };
  } catch {
    return { status: "error", code: "network" };
  } finally {
    clearTimeout(timer);
  }
}
