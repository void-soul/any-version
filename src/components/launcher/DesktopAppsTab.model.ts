import type { ScannedProgram } from "./types";

export function filterDesktopApps(list: ScannedProgram[], query: string): ScannedProgram[] {
  const q = query.trim().toLowerCase();
  if (!q) return list;
  return list.filter(
    (p) =>
      p.name.toLowerCase().includes(q) ||
      p.target.toLowerCase().includes(q) ||
      (p.params ? p.params.toLowerCase().includes(q) : false)
  );
}

export function desktopSourceLabelKey(category?: string | null): string {
  if (category === "personal") return "additem.desktopPersonal";
  if (category === "public") return "additem.desktopPublic";
  return "";
}
