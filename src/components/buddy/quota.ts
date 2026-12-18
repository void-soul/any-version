/**
 * 积分段解析 / 合并 / 轮换建议。
 *
 * 语义对齐参考实现 WorkDaddy `scripts/credit-segments.js` + `scripts/credit-rotation.js`：
 * - 同一礼包（`packageCode | source` + 到期时间）的多条记录合并成一行——官方会把「一次赠送」
 *   拆成多条记录（例如 10 条 500 表示 5000 的礼包），合并后按礼包展示；
 * - 单条记录的 `total` 不得小于 `remaining`；
 * - 已耗尽（remaining ≤ 0）的段不参与展示与建议；
 * - 轮换建议只考虑「未过期 + 有剩余」的账号：最早到期优先，同到期剩余多优先。
 */

/** 前端已解析的额度行（见 BuddyPanel `parseQuotaItems`）。 */
export interface QuotaItemLike {
  packageName: string;
  used: number;
  total: number;
  remain: number;
  unlimited?: boolean;
  cycleEndTime?: string | null;
  /** 官方礼包码（有则按它合并同一礼包的多条记录） */
  packageCode?: string;
}

// 官方计费接口历史上给同一个值换过多次字段名（对齐参考实现的别名表），
// 缺失任意一个别名都会让额度显示成 0，故集中在这里维护。
export const REMAINING_FIELDS = [
  "SlicePeriodCapacityRemainPrecise",
  "SlicePeriodCapacityRemain",
  "CycleCapacityRemainPrecise",
  "CycleCapacityRemain",
  "CapacityRemainPrecise",
  "CapacityRemain",
  "RemainPrecise",
  "Remain",
  "Remaining",
  "Balance",
];

export const TOTAL_FIELDS = [
  "SlicePeriodCapacitySizePrecise",
  "SlicePeriodCapacitySize",
  "CycleCapacitySizePrecise",
  "CycleCapacitySize",
  "CycleCapacityPrecise",
  "CycleCapacity",
  "CapacityPrecise",
  "Capacity",
  "TotalCapacityPrecise",
  "TotalCapacity",
  "PackageCapacity",
  "Quota",
  "Amount",
];

export const USED_FIELDS = [
  "SlicePeriodCapacityUsed",
  "CycleCapacityUsedPrecise",
  "CycleCapacityUsed",
  "CapacityUsedPrecise",
  "CapacityUsed",
  "Used",
  "Consumed",
];

export const EXPIRY_FIELDS = [
  "DeductionEndTime",
  "ExpiredTime",
  "SlicePeriodEndTime",
  "PackageEndTime",
  "EndTime",
  "CycleEndTime",
  "ExpireTime",
  "ExpirationTime",
  "ValidEndTime",
  "ValidPeriodEndTime",
  "EndAt",
  "ExpireAt",
];

export const LABEL_FIELDS = [
  "PackageName",
  "PackageTypeName",
  "AccountName",
  "ProductName",
  "Name",
  "RuleName",
  "Description",
];

/** 按别名表取第一个可用数值（`undefined`/`null`/`""` 与非法值都跳过）。 */
export function pickNumber(
  source: Record<string, unknown> | null | undefined,
  fields: string[]
): number | null {
  if (!source) return null;
  for (const field of fields) {
    const raw = source[field];
    if (raw === undefined || raw === null || raw === "") continue;
    const value = Number(raw);
    if (Number.isFinite(value)) return value;
  }
  return null;
}

/** 按别名表取第一个可用文本。 */
export function pickText(
  source: Record<string, unknown> | null | undefined,
  fields: string[]
): string {
  if (!source) return "";
  for (const field of fields) {
    const raw = source[field];
    if (typeof raw === "string" && raw.trim()) return raw.trim();
  }
  return "";
}

/**
 * 套餐是否为「对话积分」：对齐参考 D 0078/0079 的 `isCreditPackage`（issue #534/#534 补充）。
 *
 * - 先看 `CapacityUnit`，为空回退 `OriginUnit`，两者都缺失/为空按 credits 兼容旧响应；
 * - 只有 `credits` 或单数 `credit`（国际版 Bonus Pack）计入，`point` 等资源点包不计入；
 * - 大小写不敏感，首尾空白忽略。
 */
export function isCreditPackage(source: Record<string, unknown>): boolean {
  const unit =
    pickText(source, ["CapacityUnit"]) || pickText(source, ["OriginUnit"]);
  if (!unit) return true;
  const lower = unit.toLowerCase();
  return lower === "credits" || lower === "credit";
}

/** 按别名表取第一个可用时间戳（秒/毫秒/字符串归一为毫秒）。 */
export function pickTimestamp(
  source: Record<string, unknown> | null | undefined,
  fields: string[]
): number | null {
  if (!source) return null;
  for (const field of fields) {
    const parsed = parseCreditTimestamp(source[field]);
    if (parsed !== null) return parsed;
  }
  return null;
}

/** 单个积分段（礼包 / 到期时间 / 来源 / 剩余）。 */
export interface CreditSegment {
  remaining: number;
  total: number;
  expiresAt: number | null;
  source: string;
  packageCode: string;
}

export interface CreditSummary {
  remain: number;
  total: number;
  used: number;
  hasData: boolean;
}

export interface RotationAccount {
  accountId: string;
  uid?: string | null;
  label: string;
  segments: CreditSegment[];
}

export interface RotationCandidate {
  accountId: string;
  label: string;
  remaining: number;
  expiresAt: number | null;
}

const DEFAULT_SOURCE = "积分";

const round2 = (value: number) => Math.round(value * 100) / 100;

/** 额度数字展示（与列表/详情一致，避免各处自己格式化）。 */
export function formatQuotaNumber(value: number): string {
  if (!Number.isFinite(value)) return "0";
  return new Intl.NumberFormat("en-US", { maximumFractionDigits: 2 }).format(Math.max(0, value));
}

/** 颜色映射的天数跨度：剩余天数 ≥ 它（或永不过期）都取绿色，不再更绿。 */
export const CREDIT_EXPIRY_SPAN_DAYS = 30;

/** 绿（安全）的色相值；红（最紧急）是 0。 */
export const CREDIT_HUE_SAFE = 140;

/**
 * 距离到期的**整天数**：不足一天算 0，已过期也是 0；永不过期返回 null。
 *
 * 注意与「已过期」的区分交给 `segmentHue`：这里只给距离，不给语义。
 */
export function segmentDaysLeft(
  segment: CreditSegment,
  now: number = Date.now()
): number | null {
  if (segment.expiresAt == null) return null;
  const ms = segment.expiresAt - now;
  return ms <= 0 ? 0 : Math.floor(ms / 86_400_000);
}

/**
 * 每个方块内显示的「剩余天数」—— 与顺序无关，返回与入参等长的数组，`null` = 不显示。
 *
 * 只有两种不显示：
 * - **已过期**：积分已经用不掉，再标个天数反而像「还来得及用」；
 * - **永不过期**：没有天数可言（悬停里仍会写「永不过期」）。
 *
 * 占比再小的段也要显示 —— 放不下是**布局**问题（靠加宽整条 + 每块最小宽度解决），
 * 不该让小段的到期信息凭空消失。
 *
 * 格式：天数只给数字（方块里默认单位就是天，写 `100d` 白白多占一个字符）；
 * 超过 99 天一律 `99+` —— 方块里要的是「急不急」，一年后还是三年后没区别，
 * 精确日期在悬停里看。
 */
export function segmentDayLabels(
  segments: CreditSegment[],
  now: number = Date.now()
): (string | null)[] {
  return (segments ?? []).map((segment) => {
    const days = segmentDaysLeft(segment, now);
    // null = 永不过期，0 = 已过期
    if (days === null || days <= 0) return null;
    if (days > 99) return "99+";
    return String(days);
  });
}

/**
 * 列内的总额：**取整**，且不要千分位分隔符。
 *
 * `1,234` 的逗号和 `85.3` 的小数在窄列里都纯占地方 —— 这一列要的是量级，
 * 精确到小数点的值在悬停和用量详情里都有。
 */
export function formatQuotaPlain(value: number): string {
  if (!Number.isFinite(value)) return "0";
  return String(Math.round(Math.max(0, value)));
}

/** 方块 min-width 的上限：条内空间充裕时块也不该无限宽（等比已经由 flexGrow 决定）。 */
export const BLOCK_MAX_MIN_WIDTH = 16;

/** 数字标签的基准字号（px）：块放不下时按比例整体缩小，而不是隐藏。 */
export const BLOCK_LABEL_FONT_SIZE = 9;

/** 9px 字体下最长标签（`99+`，3 个字符）的近似宽度：缩放比例的分母。 */
export const BLOCK_LABEL_BASE_WIDTH = 18;

/**
 * 条内每个方块的 `minWidth` 与数字标签的缩放比例。
 *
 * 方块若是**固定**的最小宽度，段一多（十几二十段的账号很常见）最小宽度之和就会
 * 超过条宽 —— flex 压不下去，尾部整块被裁掉（真机截图：最后一块整个消失）。
 * 所以 minWidth 必须**按实测条宽均分**：均分值就是「所有块都恰好放得下」的上限。
 *
 * 数字**始终显示**（用户要求：再小也要显示出来）：块放不下时就按比例缩小 ——
 * 用 `transform: scale()` 缩放不占布局宽度，缩到多小都居中完整显示，不会被裁。
 */
export function blockLayout(
  count: number,
  barWidth: number
): { minWidth: number; labelScale: number } {
  if (!(count > 0) || !(barWidth > 0)) {
    return { minWidth: 0, labelScale: 0 };
  }
  // gap-px：块间 1px 间隙也要占条宽
  const per = Math.max(0, (barWidth - (count - 1)) / count);
  return {
    minWidth: Math.min(BLOCK_MAX_MIN_WIDTH, per),
    labelScale: Math.min(1, per / BLOCK_LABEL_BASE_WIDTH),
  };
}

/**
 * 到期远近 → 色相（0 = 最紧急的红，140 = 安全的绿）。
 *
 * 已过期返回 null（调用方画成灰色）：过期的积分用不掉了，再按「紧急程度」染色反而误导。
 */
export function segmentHue(segment: CreditSegment, now: number = Date.now()): number | null {
  const days = segmentDaysLeft(segment, now);
  if (days === null) return CREDIT_HUE_SAFE;
  if (days <= 0) return null;
  const ratio = Math.min(1, days / CREDIT_EXPIRY_SPAN_DAYS);
  return Math.round(ratio * CREDIT_HUE_SAFE);
}

/**
 * 时间戳归一：数字（秒 / 毫秒）与 ISO 字符串都支持，非法值返回 null。
 *
 * `0` / 负数 / 空值一律视为「到期时间未知」，返回 null（= 永不过期），**不要**当作
 * epoch 0 的 1970-01-01。参考 D（workbuddy-manager）的判定是
 * `is_expired = exp > 0 and now >= exp`：官方在账号导入时把缺失到期写为 0，
 * 而 `quota.rs::json_scalar_string` 会把数字 0 转成字符串 `"0"` 送到这里。
 * 早期把 0 解析成 1970 会让整段积分被画灰、不显示天数、并被轮换建议剔除。
 */
export function parseCreditTimestamp(value: unknown): number | null {
  if (typeof value === "number" && Number.isFinite(value)) {
    if (value <= 0) return null;
    // 秒级时间戳（< 1e12）归一为毫秒
    return value < 1e12 ? Math.round(value * 1000) : Math.round(value);
  }
  if (typeof value === "string") {
    const trimmed = value.trim();
    if (!trimmed) return null;
    const asNumber = Number(trimmed);
    if (Number.isFinite(asNumber)) return parseCreditTimestamp(asNumber);
    const parsed = Date.parse(trimmed);
    return Number.isFinite(parsed) ? parsed : null;
  }
  return null;
}

/** 额度行 → 积分段（丢弃已耗尽与不限量行；不限量由账号卡片单独展示）。 */
export function segmentsFromQuotaItems(items: QuotaItemLike[]): CreditSegment[] {
  const segments: CreditSegment[] = [];
  for (const item of items) {
    if (item.unlimited) continue;
    const remaining = Number(item.remain);
    if (!Number.isFinite(remaining) || remaining <= 0) continue;
    const rawTotal = Number(item.total);
    const total = Number.isFinite(rawTotal) ? Math.max(rawTotal, remaining) : remaining;
    segments.push({
      remaining: round2(remaining),
      total: round2(total),
      expiresAt: parseCreditTimestamp(item.cycleEndTime),
      source: item.packageName?.trim() || DEFAULT_SOURCE,
      packageCode: item.packageCode?.trim() || "",
    });
  }
  return segments;
}

function segmentKey(segment: CreditSegment): string {
  return `${segment.packageCode || segment.source || DEFAULT_SOURCE}|${segment.expiresAt ?? "unknown"}`;
}

/** 排序：先到期的在前，永不过期的排最后。 */
export function sortCreditSegments(segments: CreditSegment[]): CreditSegment[] {
  return [...segments]
    .filter((segment) => segment && Number(segment.remaining) > 0)
    .map((segment) => ({
      remaining: round2(Number(segment.remaining)),
      total: round2(Number(segment.total || segment.remaining)),
      expiresAt: segment.expiresAt ?? null,
      source: String(segment.source || DEFAULT_SOURCE),
      packageCode: String(segment.packageCode || ""),
    }))
    .sort((a, b) => {
      if (a.expiresAt === null && b.expiresAt !== null) return 1;
      if (a.expiresAt !== null && b.expiresAt === null) return -1;
      return (a.expiresAt ?? 0) - (b.expiresAt ?? 0);
    });
}

/** 同一礼包（key = 礼包码/来源 + 到期时间）的多条记录合并累加。 */
export function mergeCreditSegments(segments: CreditSegment[]): CreditSegment[] {
  const merged = new Map<string, CreditSegment>();
  for (const segment of segments ?? []) {
    if (!segment || !(Number(segment.remaining) > 0)) continue;
    const key = segmentKey(segment);
    const previous = merged.get(key);
    if (previous) {
      previous.remaining += Number(segment.remaining) || 0;
      previous.total += Number(segment.total || segment.remaining) || 0;
    } else {
      merged.set(key, {
        remaining: Number(segment.remaining) || 0,
        total: Number(segment.total || segment.remaining) || 0,
        expiresAt: segment.expiresAt ?? null,
        source: String(segment.source || DEFAULT_SOURCE),
        packageCode: String(segment.packageCode || ""),
      });
    }
  }
  return sortCreditSegments([...merged.values()]);
}

/** 汇总（先合并再求和）。 */
export function summarizeCreditSegments(segments: CreditSegment[]): CreditSummary {
  let remain = 0;
  let total = 0;
  let count = 0;
  for (const segment of segments ?? []) {
    if (!segment || !(Number(segment.remaining) > 0)) continue;
    remain += Number(segment.remaining) || 0;
    total += Number(segment.total || segment.remaining) || 0;
    count += 1;
  }
  return {
    remain: round2(remain),
    total: round2(total),
    used: round2(Math.max(0, total - remain)),
    hasData: count > 0,
  };
}

/** 最近到期且仍有剩余、且未过期的段（永不过期排最后）。 */
export function nearestExpiringSegment(
  segments: CreditSegment[],
  now: number = Date.now()
): CreditSegment | null {
  const candidates = (segments ?? [])
    .filter((segment) => segment && Number(segment.remaining) > 0)
    .filter((segment) => segment.expiresAt === null || segment.expiresAt > now)
    .sort((a, b) => {
      if (a.expiresAt === null && b.expiresAt !== null) return 1;
      if (a.expiresAt !== null && b.expiresAt === null) return -1;
      return (a.expiresAt ?? Number.MAX_SAFE_INTEGER) - (b.expiresAt ?? Number.MAX_SAFE_INTEGER);
    });
  return candidates[0] ?? null;
}

/**
 * 积分不足时的换号建议：排除当前账号与无剩余账号，最早到期优先，同到期时间取剩余多的。
 *
 * 两条与 WorkDaddy `credit-rotation.js::selectRotationCandidate`（1.2.76 语义）对齐的边界：
 * 1. **永不外过期段不算可轮换** —— 候选必须 `expiresAt !== null`，否则排在最后也没意义；
 * 2. **没有轮换价值就不建议** —— 若当前账号自己的最近到期段更早或同时到期
 *    （或干脆永不过期），换过去只会更差，返回 `null`。
 *    注意：调用方必须把**含当前账号的完整列表**传进来（本函数自己负责排除），
 *    只传"其它账号"的话这里就拿不到当前账号的段，规则 2 会失效。
 */
export function selectRotationCandidate(
  accounts: RotationAccount[],
  currentUid: string | null,
  now: number = Date.now()
): RotationCandidate | null {
  const current = String(currentUid ?? "");
  const list = accounts ?? [];
  const candidates = list
    .filter((account) => String(account.uid ?? "") !== current)
    .map((account) => ({
      account,
      segment: nearestExpiringSegment(account.segments, now),
    }))
    .filter((entry) => entry.segment && entry.segment.remaining > 0)
    // 永不外过期段不算可轮换（参考 §7：`只保留 expiresAt !== null 的候选`）
    .filter((entry) => entry.segment!.expiresAt !== null)
    .sort((a, b) => {
      const left = a.segment!.expiresAt ?? Number.MAX_SAFE_INTEGER;
      const right = b.segment!.expiresAt ?? Number.MAX_SAFE_INTEGER;
      if (left !== right) return left - right;
      return b.segment!.remaining - a.segment!.remaining;
    });

  const best = candidates[0];
  if (!best) return null;

  // 规则 2：当前账号自己更早到期（或永不过期）→ 没有轮换价值
  if (current) {
    const currentAccount = list.find((account) => String(account.uid ?? "") === current);
    const currentSegment = nearestExpiringSegment(currentAccount?.segments ?? [], now);
    if (
      currentSegment &&
      currentSegment.remaining > 0 &&
      (currentSegment.expiresAt === null ||
        currentSegment.expiresAt <= (best.segment!.expiresAt ?? Number.MAX_SAFE_INTEGER))
    ) {
      return null;
    }
  }

  return {
    accountId: best.account.accountId,
    label: best.account.label,
    remaining: best.segment!.remaining,
    expiresAt: best.segment!.expiresAt,
  };
}
