// 从页面上真实存在的按钮生成右键菜单条目。
//
// 各模块的操作（编辑、删除、置顶、复制……）本来就以按钮形式存在，这里按「离右键位置
// 由近到远」收集：先是所在的列表行，再是所在区域的按钮。选中条目等同于点击原按钮，
// 因此权限、确认框、禁用状态都与模块自身保持一致，不会出现第二套实现。
//
// 约定：
// - 列表行标 `data-ctx-row`；行本身可点击（选中/打开）时写 `data-ctx-row="click"`；
// - `data-ctx-scope` 限定收集范围（一个模块页面），弹窗天然是独立范围；
// - `data-ctx-ignore` 内的按钮不进菜单。
import i18n from "../../../i18n/index";
import { reportInvokeError } from "../../../utils/invokeOrReport";
import { toast } from "../Toast";
import type { ContextEntry, ContextSection } from "./types";

const ROW = "[data-ctx-row], tr, li";
const SCOPE = ".modal-mask, [data-ctx-scope]";
const IGNORED = '[data-ctx-ignore], [role="menu"], [role="listbox"], [aria-hidden="true"]';
/** 区域操作的数量上限：再多就成了把整页按钮抄一遍，反而找不到要用的 */
const MAX_AREA_ACTIONS = 10;
const ENOUGH_AREA_ACTIONS = 6;
const MAX_LABEL = 36;

const clean = (text: string | null | undefined) => (text ?? "").replace(/\s+/g, " ").trim();
const shorten = (text: string) =>
  text.length > MAX_LABEL ? `${text.slice(0, MAX_LABEL - 1)}…` : text;

/** 条目名称：有文字的按钮用文字；图标、符号、纯数字按钮用提示文案；都没有则不收录。 */
export function actionLabel(text: string, title: string, ariaLabel: string): string {
  // 卡片式按钮的第二行起是说明文字，菜单里只要标题
  const visible = clean(text.split("\n").find((line) => clean(line)));
  const described = clean(ariaLabel) || clean(title);
  // 取色块的「名称」只是色值，放进菜单没有意义
  if (/^#[0-9a-f]{3,8}$/i.test(visible || described)) return "";
  if (/\p{L}/u.test(visible) && (visible.length <= MAX_LABEL || !described)) return shorten(visible);
  return shorten(described);
}

export function isDangerClass(className: string): boolean {
  return /(^|[\s:-])(rose|red|danger)(-|\s|$)/.test(className);
}

/** 按名称去重：同一操作在行内和工具栏各有一个按钮时，保留离得近的那个。 */
export function dedupeSections(sections: ContextSection[]): ContextSection[] {
  const seen = new Set<string>();
  return sections
    .map((section) =>
      section.filter((entry) => {
        if (seen.has(entry.label)) return false;
        seen.add(entry.label);
        return true;
      }),
    )
    .filter((section) => section.length > 0);
}

function iconOf(button: HTMLElement): string | undefined {
  const svg = button.querySelector("svg");
  if (!svg) return undefined;
  const copy = svg.cloneNode(true) as SVGElement;
  copy.setAttribute("class", "h-3.5 w-3.5");
  copy.removeAttribute("style");
  return copy.outerHTML;
}

/** 点击原元素；菜单打开期间列表可能已刷新，元素不在了就如实提示，不静默失效。 */
function clickSource(element: HTMLElement) {
  if (element.isConnected) element.click();
  else toast(i18n.t("contextMenu.stale"), "info");
}

function toEntry(button: HTMLButtonElement): ContextEntry | null {
  if (button.closest(IGNORED) || !button.checkVisibility()) return null;
  const label = actionLabel(
    button.innerText,
    button.title,
    button.getAttribute("aria-label") ?? "",
  );
  if (!label) return null;
  return {
    label,
    iconHtml: iconOf(button),
    danger: isDangerClass(button.className),
    disabled: button.disabled,
    checked: button.getAttribute("aria-pressed") === "true" || button.getAttribute("aria-checked") === "true",
    run: () => clickSource(button),
  };
}

const isEntry = (entry: ContextEntry | null): entry is ContextEntry => entry !== null;

/** 行内文字（不含按钮文案）；整行内容都在按钮里时退回全部文字。 */
function rowText(row: HTMLElement): string {
  const walker = document.createTreeWalker(row, NodeFilter.SHOW_TEXT);
  const parts: string[] = [];
  while (walker.nextNode()) {
    const text = clean(walker.currentNode.nodeValue);
    const parent = walker.currentNode.parentElement;
    // 分组行只取自己的标题，不把下级各行的文字也带上
    if (text && !parent?.closest("button") && parent?.closest(ROW) === row) parts.push(text);
  }
  return parts.join(" ") || clean(row.innerText);
}

export function copyText(text: string) {
  navigator.clipboard
    .writeText(text)
    .then(() => toast(i18n.t("contextMenu.copied")))
    .catch((err) =>
      reportInvokeError(err, {
        context: "contextMenu.copy",
        notify: true,
        message: i18n.t("contextMenu.copyFailed"),
      }),
    );
}

function rowSection(row: HTMLElement): ContextSection {
  const actions = [...row.querySelectorAll("button")]
    .filter((button) => button.closest(ROW) === row)
    .map(toEntry)
    .filter(isEntry);
  const section: ContextSection = [];
  if (row.dataset.ctxRow === "click") {
    section.push({ label: i18n.t("contextMenu.openItem"), run: () => clickSource(row) });
  }
  section.push(...actions);
  const text = rowText(row);
  if (text) section.push({ label: i18n.t("contextMenu.copyRow"), run: () => copyText(text) });
  return section;
}

/** 由近到远收集行外按钮：凑够常用数量就停，避免把整页按钮都搬进菜单。 */
function areaSection(from: Element, scope: Element): ContextSection {
  const seen = new Set<Element>();
  const section: ContextSection = [];
  let element: Element | null = from;
  while (element && section.length < ENOUGH_AREA_ACTIONS) {
    for (const button of element.querySelectorAll("button")) {
      if (section.length >= MAX_AREA_ACTIONS) break;
      if (seen.has(button)) continue;
      seen.add(button);
      if (button.closest(SCOPE) !== scope.closest(SCOPE) || button.closest(ROW)) continue;
      const entry = toEntry(button);
      // 区域操作只列当前能用的；行内操作则保留禁用项，让人知道有这个功能
      if (entry && !entry.disabled) section.push(entry);
    }
    if (element === scope) break;
    element = element.parentElement;
  }
  return section;
}

/** 右键位置对应的模块操作：所在行 → 外层行 → 所在区域。 */
export function pageActionSections(target: Element): ContextSection[] {
  const scope = target.closest(SCOPE) ?? document.body;
  const sections: ContextSection[] = [];
  let areaStart: Element = target;
  let row = target.closest<HTMLElement>(ROW);
  for (let depth = 0; row && scope.contains(row) && depth < 2; depth += 1) {
    sections.push(rowSection(row));
    areaStart = row.parentElement ?? row;
    row = row.parentElement?.closest<HTMLElement>(ROW) ?? null;
  }
  sections.push(areaSection(areaStart, scope));
  return sections;
}
