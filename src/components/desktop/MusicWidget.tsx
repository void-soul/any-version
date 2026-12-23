import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import {
  Music,
  Pause,
  Play,
  Repeat,
  Repeat1,
  Shuffle,
  SkipBack,
  SkipForward,
  Volume2,
  VolumeX,
} from "lucide-react";
import { desktopApi } from "./desktopApi";
import {
  formatTime,
  type MusicSettings,
  type PlayMode,
  type PlayerState,
} from "../music/types";
import { useVisibleInterval } from "../../utils/useVisibleInterval";
import { reportInvokeError } from "../../utils/invokeOrReport";

const MODE_ORDER: PlayMode[] = ["sequence", "shuffle", "single"];
const MODE_LABEL_KEY: Record<PlayMode, string> = {
  sequence: "desktop.music.modeSequence",
  shuffle: "desktop.music.modeShuffle",
  single: "desktop.music.modeSingle",
};

/** 音乐小组件：迷你播放器，支持播放控制、进度跳转、音量与播放模式。 */
export default function MusicWidget() {
  const { t } = useTranslation();
  const [state, setState] = useState<PlayerState | null>(null);
  const [mode, setMode] = useState<PlayMode>("sequence");
  const [volumeDraft, setVolumeDraft] = useState<number | null>(null);
  const [seeking, setSeeking] = useState<number | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const volumeTimer = useRef<number | null>(null);
  const lastVolumeRef = useRef(0.8);

  const refresh = useCallback(() => {
    invoke<PlayerState>("music_get_state")
      .then((next) => {
        setState(next);
        if (next.volume > 0.001) lastVolumeRef.current = next.volume;
        setError("");
      })
      .catch((err) => {
        setError(String(err));
        reportInvokeError(err, "desktop.music.getState");
      });
  }, []);

  useVisibleInterval(refresh, 800);

  useEffect(() => {
    invoke<MusicSettings>("music_get_settings")
      .then((settings) => setMode(settings.play_mode || "sequence"))
      .catch((err) => reportInvokeError(err, "desktop.music.getSettings"));
    return () => {
      if (volumeTimer.current !== null) window.clearTimeout(volumeTimer.current);
    };
  }, []);

  const run = (command: "music_toggle" | "music_prev" | "music_next") => {
    if (busy) return;
    setBusy(true);
    invoke(command)
      .then(() => refresh())
      .catch((err) =>
        reportInvokeError(err, {
          context: `desktop.music.${command}`,
          notify: true,
          message: t("desktop.music.actionFailed"),
        }),
      )
      .finally(() => setBusy(false));
  };

  const applyVolume = (next: number, immediate = false) => {
    const clamped = Math.max(0, Math.min(1, next));
    setVolumeDraft(clamped);
    if (volumeTimer.current !== null) window.clearTimeout(volumeTimer.current);
    const send = () => {
      invoke<PlayerState>("music_set_volume", { volume: clamped })
        .then((nextState) => {
          setState(nextState);
          setVolumeDraft(null);
        })
        .catch((err) => {
          setVolumeDraft(null);
          reportInvokeError(err, {
            context: "desktop.music.setVolume",
            notify: true,
            message: t("desktop.music.actionFailed"),
          });
        });
    };
    if (immediate) send();
    else volumeTimer.current = window.setTimeout(send, 140);
  };

  const toggleMute = () => {
    const current = state?.volume ?? 0;
    if (current > 0.001) {
      lastVolumeRef.current = current;
      applyVolume(0, true);
    } else {
      applyVolume(lastVolumeRef.current || 0.8, true);
    }
  };

  const seekTo = (ratio: number) => {
    const duration = state?.duration_ms ?? 0;
    if (duration <= 0) return;
    const target = Math.round(Math.min(1, Math.max(0, ratio)) * duration);
    setSeeking(target);
    invoke<PlayerState>("music_seek", { positionMs: target })
      .then((next) => {
        setState(next);
        setSeeking(null);
      })
      .catch((err) => {
        setSeeking(null);
        reportInvokeError(err, {
          context: "desktop.music.seek",
          notify: true,
          message: t("desktop.music.actionFailed"),
        });
      });
  };

  const cycleMode = () => {
    if (busy) return;
    setBusy(true);
    invoke<MusicSettings>("music_get_settings")
      .then((settings) => {
        const currentMode = settings.play_mode || mode;
        const next = MODE_ORDER[(MODE_ORDER.indexOf(currentMode) + 1) % MODE_ORDER.length];
        return invoke("music_update_settings", {
          settings: { ...settings, play_mode: next },
        }).then(() => {
          setMode(next);
          refresh();
        });
      })
      .catch((err) =>
        reportInvokeError(err, {
          context: "desktop.music.updateSettings",
          notify: true,
          message: t("desktop.music.actionFailed"),
        }),
      )
      .finally(() => setBusy(false));
  };

  const openMusic = () => {
    desktopApi.openModule("music").catch((err) => reportInvokeError(err, "desktop.music.open"));
  };

  if (error && !state) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-2 px-3 text-caption text-slate-400">
        <span>{t("desktop.music.loadFailed")}</span>
        <button type="button" onClick={refresh} className="ui-btn px-2 h-6 text-tiny">
          {t("desktop.refresh")}
        </button>
      </div>
    );
  }

  const title = state?.title || "";
  const artist = state?.artist || "";
  const playing = state?.status === "playing";
  const duration = state?.duration_ms ?? 0;
  const position = seeking ?? state?.position_ms ?? 0;
  const percent = duration > 0 ? Math.min(100, Math.max(0, (position / duration) * 100)) : 0;
  const volume = volumeDraft ?? state?.volume ?? 0;
  const muted = volume <= 0.001;
  const ModeIcon = mode === "shuffle" ? Shuffle : mode === "single" ? Repeat1 : Repeat;

  if (!title) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-2 px-3 text-center">
        <Music className="h-6 w-6 text-slate-600" />
        <div className="text-caption text-slate-400">{t("desktop.music.empty")}</div>
        <div className="text-tiny text-slate-500">{t("desktop.music.emptyHint")}</div>
        <button type="button" onClick={openMusic} className="ui-btn px-2.5 h-7 text-tiny">
          {t("desktop.music.openMusic")}
        </button>
      </div>
    );
  }

  return (
    <div className="flex h-full flex-col justify-center gap-2 px-3 py-2">
      <div className="min-w-0">
        <div className="truncate text-title font-semibold text-slate-100" title={title}>
          {title}
        </div>
        <div className="truncate text-tiny text-slate-400" title={artist}>
          {artist || t("desktop.music.unknownArtist")}
        </div>
      </div>
      <div className="flex items-center gap-2">
        <span className="w-9 text-right text-micro tabular-nums text-slate-500">
          {formatTime(position)}
        </span>
        <button
          type="button"
          disabled={duration <= 0}
          aria-label={t("desktop.music.seek")}
          title={t("desktop.music.seek")}
          onClick={(event) => {
            const rect = event.currentTarget.getBoundingClientRect();
            if (rect.width > 0) seekTo((event.clientX - rect.left) / rect.width);
          }}
          className="flex h-3 flex-1 items-center disabled:cursor-default"
        >
          <span className="h-1.5 w-full overflow-hidden rounded-full bg-white/10 transition-colors hover:bg-white/15">
            <span
              className="block h-full rounded-full bg-[var(--module-accent,#ff2d95)] transition-[width] duration-300"
              style={{ width: `${percent}%` }}
            />
          </span>
        </button>
        <span className="w-9 text-micro tabular-nums text-slate-500">
          {formatTime(duration)}
        </span>
      </div>
      <div className="flex items-center gap-2">
        <div className="flex shrink-0 items-center gap-2">
          <button
            type="button"
            aria-label={t("desktop.music.prev")}
            title={t("desktop.music.prev")}
            onClick={() => run("music_prev")}
            disabled={busy}
            className="flex h-8 w-8 items-center justify-center rounded-full bg-white/5 text-slate-300 transition-colors hover:bg-white/15 disabled:opacity-40"
          >
            <SkipBack className="h-4 w-4" />
          </button>
          <button
            type="button"
            aria-label={t("desktop.music.playPause")}
            title={t("desktop.music.playPause")}
            onClick={() => run("music_toggle")}
            disabled={busy}
            className="flex h-10 w-10 items-center justify-center rounded-full bg-[var(--module-accent,#ff2d95)] text-white transition-opacity hover:opacity-85 disabled:opacity-40"
          >
            {playing ? <Pause className="h-5 w-5" /> : <Play className="h-5 w-5" />}
          </button>
          <button
            type="button"
            aria-label={t("desktop.music.next")}
            title={t("desktop.music.next")}
            onClick={() => run("music_next")}
            disabled={busy}
            className="flex h-8 w-8 items-center justify-center rounded-full bg-white/5 text-slate-300 transition-colors hover:bg-white/15 disabled:opacity-40"
          >
            <SkipForward className="h-4 w-4" />
          </button>
        </div>
        <div className="ml-auto flex min-w-0 items-center gap-1.5">
          <button
            type="button"
            aria-label={muted ? t("desktop.music.unmute") : t("desktop.music.mute")}
            title={muted ? t("desktop.music.unmute") : t("desktop.music.mute")}
            onClick={toggleMute}
            className="flex h-6 w-6 shrink-0 items-center justify-center rounded-ctl text-slate-400 hover:bg-white/10 hover:text-slate-200"
          >
            {muted ? <VolumeX className="h-3.5 w-3.5" /> : <Volume2 className="h-3.5 w-3.5" />}
          </button>
          <input
            type="range"
            min={0}
            max={1}
            step={0.01}
            value={volume}
            aria-label={t("desktop.music.volume")}
            title={t("desktop.music.volume")}
            onChange={(event) => applyVolume(Number(event.target.value))}
            className="h-1 w-12 min-w-0 shrink accent-[var(--module-accent,#ff2d95)]"
          />
          <button
            type="button"
            disabled={busy}
            aria-label={t(MODE_LABEL_KEY[mode])}
            title={t(MODE_LABEL_KEY[mode])}
            onClick={cycleMode}
            className="flex h-6 w-6 shrink-0 items-center justify-center rounded-ctl text-slate-400 hover:bg-white/10 hover:text-slate-200 disabled:opacity-40"
          >
            <ModeIcon className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>
    </div>
  );
}
