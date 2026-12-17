import { useEffect } from "react";

/** 录制期间常驻的选区边框：透明窗口 + 红色描边，鼠标穿透且不参与屏幕捕获。 */
export default function RecordFrame() {
  useEffect(() => {
    document.documentElement.style.background = "transparent";
    document.body.style.background = "transparent";
    document.body.style.overflow = "hidden";
    document.body.style.margin = "0";
  }, []);

  return (
    <div
      className="fixed inset-0 select-none"
      style={{
        boxSizing: "border-box",
        border: "3px solid #ef4444",
        boxShadow: "inset 0 0 0 1px rgba(255, 255, 255, 0.45)",
      }}
    />
  );
}
