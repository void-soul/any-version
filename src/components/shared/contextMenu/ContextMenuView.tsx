import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Check } from "lucide-react";
import type { ContextEntry, ContextSection } from "./types";

const EDGE = 4;

/** 右键菜单视图：夹在窗口内显示，支持方向键 / 回车 / Esc，不抢焦点以保住输入框选区。 */
export function ContextMenuView({ x, y, sections, onClose }: {
  x: number;
  y: number;
  sections: ContextSection[];
  onClose: () => void;
}) {
  const rootRef = useRef<HTMLDivElement>(null);
  const [position, setPosition] = useState({ left: x, top: y });
  const [active, setActive] = useState(-1);
  const entries = useMemo(() => sections.flat(), [sections]);

  useLayoutEffect(() => {
    const box = rootRef.current?.getBoundingClientRect();
    if (!box) return;
    setPosition({
      left: Math.max(EDGE, Math.min(x, window.innerWidth - box.width - EDGE)),
      top: Math.max(EDGE, Math.min(y, window.innerHeight - box.height - EDGE)),
    });
  }, [x, y, sections]);

  const select = (entry: ContextEntry) => {
    if (entry.disabled) return;
    onClose();
    entry.run();
  };

  useEffect(() => {
    const onPointer = (event: Event) => {
      if (!rootRef.current?.contains(event.target as Node)) onClose();
    };
    const move = (step: number) =>
      setActive((current) => {
        for (let i = 1; i <= entries.length; i += 1) {
          const from = current < 0 && step < 0 ? 0 : current;
          const next = (from + step * i + entries.length * i) % entries.length;
          if (!entries[next].disabled) return next;
        }
        return current;
      });
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "ArrowDown") move(1);
      else if (event.key === "ArrowUp") move(-1);
      else if (event.key === "Enter" && active >= 0) select(entries[active]);
      else {
        onClose();
        if (event.key !== "Escape") return;
      }
      event.preventDefault();
      event.stopImmediatePropagation();
    };
    window.addEventListener("mousedown", onPointer, true);
    window.addEventListener("wheel", onPointer, true);
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("blur", onClose);
    window.addEventListener("resize", onClose);
    return () => {
      window.removeEventListener("mousedown", onPointer, true);
      window.removeEventListener("wheel", onPointer, true);
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("blur", onClose);
      window.removeEventListener("resize", onClose);
    };
  });

  return (
    <div
      ref={rootRef}
      role="menu"
      style={{ ...position, maxHeight: `calc(100vh - ${EDGE * 2}px)`, maxWidth: `calc(100vw - ${EDGE * 2}px)` }}
      className="fixed z-[10001] min-w-[168px] select-none overflow-y-auto rounded-ctl border border-border bg-surface-modal p-1 text-slate-200 shadow-2xl shadow-black/60"
      onMouseDown={(event) => event.preventDefault()}
    >
      {sections.map((section, index) => (
        <div data-ctx-row key={index} className={index > 0 ? "mt-1 border-t border-white/10 pt-1" : ""}>
          {section.map((entry) => {
            const at = entries.indexOf(entry);
            return (
              <button
                key={at}
                type="button"
                role="menuitem"
                tabIndex={-1}
                disabled={entry.disabled}
                onMouseEnter={() => setActive(at)}
                onMouseLeave={() => setActive(-1)}
                onClick={() => select(entry)}
                className={`flex w-full items-center gap-2 rounded-ctl px-2 py-1 text-left text-caption disabled:opacity-40 ${
                  entry.danger ? "text-rose-300" : ""
                } ${at === active ? "bg-white/10" : ""}`}
              >
                <span className="flex h-3.5 w-3.5 shrink-0 items-center justify-center">
                  {entry.checked ? (
                    <Check className="h-3.5 w-3.5 text-[var(--module-accent)]" />
                  ) : entry.iconHtml ? (
                    // 图标克隆自本页面已渲染的按钮，不含外部内容
                    <span dangerouslySetInnerHTML={{ __html: entry.iconHtml }} />
                  ) : null}
                </span>
                <span className="min-w-0 flex-1 truncate">{entry.label}</span>
                {entry.hint && <span className="shrink-0 text-micro text-slate-500">{entry.hint}</span>}
              </button>
            );
          })}
        </div>
      ))}
    </div>
  );
}
