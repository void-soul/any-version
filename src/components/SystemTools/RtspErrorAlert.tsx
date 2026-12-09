import { AlertCircle } from "lucide-react";

/**
 * 实例错误提示条。
 *
 * 抽成独立组件的原因：`RtspServer.tsx` 在 `scripts/large-file-baseline.json` 的
 * 存量白名单里（只许收缩），而这里还要接上后端 RTSP 状态的 `lastError`
 * （此前类型里定义了但面板从未渲染，启动后中途失败只能看到实例变回未运行）。
 */
export function RtspErrorAlert({ message }: { message?: string | null }) {
  if (!message) return null;
  return (
    <div role="alert" className="p-3.5 rounded-card bg-rose-500/10 border border-rose-500/20 text-body text-rose-300 flex items-start gap-2.5">
      <AlertCircle className="w-4 h-4 flex-shrink-0 mt-0.5" />
      <div className="min-w-0 whitespace-pre-wrap font-mono text-caption leading-relaxed">{message}</div>
    </div>
  );
}
