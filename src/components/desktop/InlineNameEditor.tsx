import { Check, X } from "lucide-react";

interface Props {
  value: string;
  onChange: (value: string) => void;
  placeholder: string;
  confirmLabel: string;
  cancelLabel: string;
  onConfirm: () => void;
  onCancel: () => void;
}

/** 分组名称的行内输入框（新建/重命名共用），Enter 确认、Esc 取消。 */
export default function InlineNameEditor({
  value,
  onChange,
  placeholder,
  confirmLabel,
  cancelLabel,
  onConfirm,
  onCancel,
}: Props) {
  return (
    <span className="flex shrink-0 items-center gap-1">
      <input
        autoFocus
        value={value}
        onChange={(event) => onChange(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Enter") onConfirm();
          if (event.key === "Escape") onCancel();
        }}
        placeholder={placeholder}
        className="ui-input h-6 w-24 px-1.5 text-tiny"
      />
      <button
        type="button"
        title={confirmLabel}
        aria-label={confirmLabel}
        onClick={onConfirm}
        className="flex h-6 w-6 items-center justify-center rounded-ctl bg-white/5 text-slate-300 hover:bg-white/10"
      >
        <Check className="h-3.5 w-3.5" />
      </button>
      <button
        type="button"
        title={cancelLabel}
        aria-label={cancelLabel}
        onClick={onCancel}
        className="flex h-6 w-6 items-center justify-center rounded-ctl bg-white/5 text-slate-300 hover:bg-white/10"
      >
        <X className="h-3.5 w-3.5" />
      </button>
    </span>
  );
}
