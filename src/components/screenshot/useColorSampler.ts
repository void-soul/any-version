import { useCallback, useRef, useState } from "react";
import type { Point } from "./annotationModel";
import { rgbToHex } from "./colorFormat";
import {
  MAGNIFIER_CENTER_COL,
  MAGNIFIER_CENTER_ROW,
  MAGNIFIER_COLS,
  MAGNIFIER_OUT_OF_BOUNDS,
  MAGNIFIER_ROWS,
  clampPhysicalPoint,
} from "./colorMagnifier";

export interface ColorSample {
  point: Point;
  color: string;
  /** 以取样点为中心的像素块（行优先，长度 cols*rows），越界填充 MAGNIFIER_OUT_OF_BOUNDS。 */
  grid: string[];
}

const GRID_SIZE = MAGNIFIER_COLS * MAGNIFIER_ROWS;
const fillEmptyGrid = () => new Array<string>(GRID_SIZE).fill(MAGNIFIER_OUT_OF_BOUNDS);

/** 在冻结帧 / 录像回放底图上按物理像素取样：返回取色状态、光标下色值与放大镜像素网格。 */
export function useColorSampler(
  bg: ImageBitmap | HTMLCanvasElement | null,
  onPick: (color: string) => void,
) {
  const [picking, setPicking] = useState(false);
  const [sample, setSample] = useState<ColorSample | null>(null);
  const sampleRef = useRef<ColorSample | null>(null);
  const gridCanvasRef = useRef<HTMLCanvasElement | null>(null);

  const applySample = useCallback((next: ColorSample | null) => {
    sampleRef.current = next;
    setSample(next);
  }, []);

  const sampleAt = useCallback(
    (point: Point): ColorSample => {
      if (!bg || bg.width <= 0 || bg.height <= 0) {
        return { point: { x: 0, y: 0 }, color: "#000000", grid: fillEmptyGrid() };
      }
      const clamped = clampPhysicalPoint(point, bg.width, bg.height);
      let canvas = gridCanvasRef.current;
      if (!canvas) {
        canvas = document.createElement("canvas");
        canvas.width = MAGNIFIER_COLS;
        canvas.height = MAGNIFIER_ROWS;
        gridCanvasRef.current = canvas;
      }
      const ctx = canvas.getContext("2d", { willReadFrequently: true });
      if (!ctx) {
        return { point: clamped, color: "#000000", grid: fillEmptyGrid() };
      }
      ctx.imageSmoothingEnabled = false;
      ctx.fillStyle = MAGNIFIER_OUT_OF_BOUNDS;
      ctx.fillRect(0, 0, MAGNIFIER_COLS, MAGNIFIER_ROWS);
      const originX = clamped.x - MAGNIFIER_CENTER_COL;
      const originY = clamped.y - MAGNIFIER_CENTER_ROW;
      const sx = Math.max(0, originX);
      const sy = Math.max(0, originY);
      const ex = Math.min(bg.width, originX + MAGNIFIER_COLS);
      const ey = Math.min(bg.height, originY + MAGNIFIER_ROWS);
      if (ex > sx && ey > sy) {
        ctx.drawImage(bg, sx, sy, ex - sx, ey - sy, sx - originX, sy - originY, ex - sx, ey - sy);
      }
      const data = ctx.getImageData(0, 0, MAGNIFIER_COLS, MAGNIFIER_ROWS).data;
      const grid = new Array<string>(GRID_SIZE);
      for (let i = 0; i < GRID_SIZE; i++) {
        grid[i] = rgbToHex(data[i * 4], data[i * 4 + 1], data[i * 4 + 2]);
      }
      const center = grid[MAGNIFIER_CENTER_ROW * MAGNIFIER_COLS + MAGNIFIER_CENTER_COL];
      return { point: clamped, color: center, grid };
    },
    [bg],
  );

  const startPicking = useCallback(() => {
    applySample(null);
    setPicking(true);
  }, [applySample]);

  const stopPicking = useCallback(() => {
    setPicking(false);
    applySample(null);
  }, [applySample]);

  const togglePicking = useCallback(() => {
    applySample(null);
    setPicking((active) => !active);
  }, [applySample]);

  const moveSample = useCallback(
    (point: Point) => {
      applySample(sampleAt(point));
    },
    [applySample, sampleAt],
  );

  const nudgeSample = useCallback(
    (dx: number, dy: number, step = 1) => {
      const current = sampleRef.current;
      if (!current) return;
      applySample(
        sampleAt({
          x: current.point.x + dx * step,
          y: current.point.y + dy * step,
        }),
      );
    },
    [applySample, sampleAt],
  );

  const clearSample = useCallback(() => applySample(null), [applySample]);

  const pickAt = useCallback(
    (point: Point) => {
      // 方向键微调后取样点会偏离实际光标，点击确认时以放大镜当前预览的像素为准。
      const sampled = sampleAt(sampleRef.current?.point ?? point);
      onPick(sampled.color);
      setPicking(false);
      applySample(null);
    },
    [applySample, onPick, sampleAt],
  );

  return {
    picking,
    sample,
    startPicking,
    stopPicking,
    togglePicking,
    moveSample,
    nudgeSample,
    clearSample,
    pickAt,
  };
}
