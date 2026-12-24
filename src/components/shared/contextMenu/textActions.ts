// 文本相关的右键条目：输入框编辑、选中文字、链接。
import { openUrl } from "@tauri-apps/plugin-opener";
import i18n from "../../../i18n/index";
import { reportInvokeError } from "../../../utils/invokeOrReport";
import { copyText } from "./pageActions";
import type { ContextSection } from "./types";

type TextField = HTMLInputElement | HTMLTextAreaElement;

const TEXT_INPUT_TYPES = new Set([
  "text", "search", "url", "tel", "email", "password", "number", "",
]);

function textFieldOf(target: Element): TextField | HTMLElement | null {
  const field = target.closest<TextField>("input, textarea");
  if (field) {
    const isText = field.tagName === "TEXTAREA" || TEXT_INPUT_TYPES.has(field.type);
    return isText && !field.disabled ? field : null;
  }
  const editable = target.closest<HTMLElement>("[contenteditable]");
  return editable?.isContentEditable ? editable : null;
}

function selectionIn(field: TextField | HTMLElement): boolean {
  if ("value" in field) {
    // number / email 输入框不提供选区位置，此时只能按「有内容」处理
    if (field.selectionStart === null) return field.value !== "";
    return field.selectionStart !== field.selectionEnd;
  }
  return !window.getSelection()?.isCollapsed;
}

function pasteInto(field: TextField | HTMLElement) {
  navigator.clipboard
    .readText()
    .then((text) => {
      field.focus();
      // insertText 会触发 input 事件并保留撤销记录，受控输入框也能正常更新
      if (text) document.execCommand("insertText", false, text);
    })
    .catch((err) =>
      reportInvokeError(err, {
        context: "contextMenu.paste",
        notify: true,
        message: i18n.t("contextMenu.pasteFailed"),
      }),
    );
}

function fieldSection(field: TextField | HTMLElement): ContextSection {
  const readOnly = "readOnly" in field && field.readOnly;
  const secret = "type" in field && field.type === "password";
  const selected = selectionIn(field) && !secret;
  const exec = (command: string) => () => {
    field.focus();
    document.execCommand(command);
  };
  return [
    { label: i18n.t("contextMenu.cut"), hint: "Ctrl+X", disabled: !selected || readOnly, run: exec("cut") },
    { label: i18n.t("contextMenu.copy"), hint: "Ctrl+C", disabled: !selected, run: exec("copy") },
    { label: i18n.t("contextMenu.paste"), hint: "Ctrl+V", disabled: readOnly, run: () => pasteInto(field) },
    { label: i18n.t("contextMenu.selectAll"), hint: "Ctrl+A", run: exec("selectAll") },
  ];
}

export function textSections(target: Element): ContextSection[] {
  const sections: ContextSection[] = [];
  const field = textFieldOf(target);
  if (field) {
    sections.push(fieldSection(field));
  } else {
    const selected = window.getSelection()?.toString() ?? "";
    if (selected.trim()) {
      sections.push([
        { label: i18n.t("contextMenu.copySelection"), hint: "Ctrl+C", run: () => copyText(selected) },
      ]);
    }
  }
  const href = target.closest<HTMLAnchorElement>("a[href]")?.href ?? "";
  if (/^https?:/i.test(href)) {
    sections.push([
      {
        label: i18n.t("contextMenu.openLink"),
        run: () => {
          openUrl(href).catch((err) =>
            reportInvokeError(err, {
              context: "contextMenu.openLink",
              notify: true,
              message: i18n.t("contextMenu.openLinkFailed"),
            }),
          );
        },
      },
      { label: i18n.t("contextMenu.copyLink"), run: () => copyText(href) },
    ]);
  }
  return sections;
}
