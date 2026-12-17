import { AlertTriangle, Download, FolderOpen, Loader2 } from "lucide-react";

export interface BinAssetsProgressState {
  downloaded: number;
  total: number;
  speed: string;
  phase: string;
}

interface BinAssetsModalProps {
  missing: string[];
  dataDir: string;
  oldDataDir: string;
  downloading: boolean;
  migrating: boolean;
  progress: BinAssetsProgressState;
  error: string | null;
  onDataDirChange: (value: string) => void;
  onBrowse: () => void;
  onDownload: () => void;
}

const OCR_ASSET_NAME = "ocr";

/** 首次启动缺失运行组件（ffmpeg/lego/mediamtx/mihomo）或离线 OCR 环境时的全屏阻塞下载弹窗。 */
export default function BinAssetsModal({
  missing,
  dataDir,
  oldDataDir,
  downloading,
  migrating,
  progress,
  error,
  onDataDirChange,
  onBrowse,
  onDownload,
}: BinAssetsModalProps) {
  const normalizePath = (s: string) => s.trim().replace(/[\\/]+$/, "");
  const effectiveBinDir = (dataDir.trim() || oldDataDir || "…").replace(/[\\/]+$/, "");
  const needsOcr = missing.includes(OCR_ASSET_NAME);
  const needsRuntime = missing.some((m) => m !== OCR_ASSET_NAME);
  const sizeMb = (needsRuntime ? 209 : 0) + (needsOcr ? 34 : 0);
  const sizeHint =
    needsRuntime && needsOcr
      ? "运行组件约 209\u00a0MB + 离线 OCR 环境约 34\u00a0MB，共约 243\u00a0MB"
      : needsOcr
        ? "约 34\u00a0MB"
        : "约 209\u00a0MB";
  const desc = needsRuntime && needsOcr
    ? "以下运行组件与离线 OCR 环境缺失，应用部分功能（代理 / 媒体流 / 证书 / 截图文字识别等）依赖它们。"
    : needsOcr
      ? "离线 OCR 环境缺失（截图文字识别依赖 PP-OCRv6 模型与 ONNX Runtime）。"
      : "以下运行组件缺失，应用部分功能（代理 / 媒体流 / 证书等）依赖它们。";
  const dirChanged =
    Boolean(dataDir.trim()) && normalizePath(dataDir) !== normalizePath(oldDataDir);

  return (
    <div className="fixed inset-0 z-[10000] flex items-center justify-center bg-black/70 backdrop-blur-sm">
      <div className="w-[440px] max-w-[94vw] max-h-[92vh] overflow-y-auto rounded-panel border border-white/10 bg-slate-900/95 shadow-2xl shadow-black/60 p-6">
        <div className="flex items-center gap-2.5 mb-3">
          <AlertTriangle className="w-5 h-5 text-amber-400 flex-shrink-0" />
          <h2 className="text-[15px] font-bold text-white">
            {needsRuntime ? "需要下载运行组件" : "需要下载离线 OCR 环境"}
          </h2>
        </div>
        <p className="text-body text-slate-400 leading-relaxed mb-3">
          {desc}
          请下载后继续使用（{sizeHint}，解压至{" "}
          <code className="text-tiny text-amber-300/90 break-all">
            {effectiveBinDir}\bin
          </code>
          ）。
        </p>
        <div className="flex flex-wrap gap-1.5 mb-3">
          {missing.map((m) => (
            <span
              key={m}
              className="px-2 py-0.5 rounded-md bg-amber-500/10 border border-amber-500/20 text-tiny text-amber-300 font-mono"
            >
              {m === OCR_ASSET_NAME ? "ocr（离线文字识别）" : m}
            </span>
          ))}
        </div>

        {/* 数据目录（全局路径）选择：下载前可先确定存储位置 */}
        <div className="mb-4 rounded-card border border-white/10 bg-white/[0.03] p-3">
          <div className="flex items-center gap-1.5 mb-2">
            <FolderOpen className="w-3.5 h-3.5 text-sky-400 flex-shrink-0" />
            <span className="text-caption font-semibold text-slate-300">
              数据目录（全局路径 data_dir）
            </span>
            {dirChanged && (
              <span className="ml-auto text-micro text-amber-300 bg-amber-500/10 border border-amber-500/20 rounded px-1.5 py-0.5 flex-shrink-0">
                已修改，下载前将迁移
              </span>
            )}
          </div>
          <div className="flex items-center gap-2">
            <input
              type="text"
              value={dataDir}
              disabled={downloading}
              onChange={(e) => onDataDirChange(e.target.value)}
              className="flex-1 min-w-0 glass-input px-3 py-2 text-caption font-mono bg-black/30 border border-white/10 rounded-ctl focus:outline-none focus:border-sky-400/50 disabled:opacity-50"
              placeholder="e.g. D:\Kira"
            />
            <button
              onClick={onBrowse}
              disabled={downloading}
              className="p-2 bg-white/5 hover:bg-white/10 text-slate-400 hover:text-slate-200 rounded-ctl border border-white/5 cursor-pointer transition-all flex-shrink-0 disabled:opacity-50"
              title="选择文件夹"
            >
              <FolderOpen className="w-3.5 h-3.5" />
            </button>
          </div>
          <p className="text-micro text-slate-500 mt-1.5 leading-relaxed">
            所有可变数据（SDK、运行组件、Node 服务、证书、数据库）都存储在此目录下
            {oldDataDir ? (
              <>
                ，当前默认{" "}
                <code className="text-slate-400 break-all">{oldDataDir}</code>
              </>
            ) : null}
            。
          </p>
          <div className="mt-1.5 text-micro font-mono text-slate-500 space-y-0.5 leading-relaxed break-all">
            <div>
              <span className="text-amber-400">运行组件</span>{" "}
              {effectiveBinDir}\bin
            </div>
            <div>
              <span className="text-cyan-400">SDK</span> {effectiveBinDir}\sdk
            </div>
            <div>
              <span className="text-emerald-400">Node 服务</span>{" "}
              {effectiveBinDir}\node-projects
            </div>
            <div>
              <span className="text-teal-400">证书</span> {effectiveBinDir}\certs
            </div>
          </div>
        </div>

        {progress.phase === "extracting" && (
          <p className="text-caption text-sky-300 mb-2 flex items-center gap-1.5">
            <Loader2 className="w-3 h-3 animate-spin" /> 正在解压…
          </p>
        )}

        {progress.total > 0 && (
          <div className="mb-3">
            <div className="h-2 rounded-full bg-white/10 overflow-hidden">
              <div
                className="h-full rounded-full bg-gradient-to-r from-amber-400 to-orange-500 transition-all duration-150"
                style={{
                  width: `${progress.total > 0 ? Math.min(100, (progress.downloaded / progress.total) * 100) : 0}%`,
                }}
              />
            </div>
            <div className="flex justify-between mt-1 text-tiny text-slate-500 font-mono">
              <span>
                {(progress.downloaded / 1024 / 1024).toFixed(1)} / {(progress.total / 1024 / 1024).toFixed(1)} MB
              </span>
              <span>{progress.speed}</span>
            </div>
          </div>
        )}

        {error && (
          <p className="text-caption text-red-400 mb-3 break-all">下载失败：{error}</p>
        )}

        <button
          onClick={onDownload}
          disabled={downloading}
          className="w-full flex items-center justify-center gap-2 py-2.5 rounded-card bg-amber-500 hover:bg-amber-400 disabled:opacity-50 disabled:cursor-not-allowed text-title font-bold text-slate-900 transition-all"
        >
          {downloading ? (
            migrating ? (
              <>
                <Loader2 className="w-4 h-4 animate-spin" /> 正在迁移数据…
              </>
            ) : (
              <>
                <Loader2 className="w-4 h-4 animate-spin" /> 下载中…
              </>
            )
          ) : (
            <>
              <Download className="w-4 h-4" /> 开始下载（约 {sizeMb} MB）
            </>
          )}
        </button>
      </div>
    </div>
  );
}
