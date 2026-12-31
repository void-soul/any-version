/** ReactFlow `useReactFlow().fitView` 的兼容子集，避免通用工具直接依赖画布实例类型。 */
export type FlowFitViewOptions = {
  padding?: number;
  duration?: number;
  maxZoom?: number;
  nodes?: Array<{ id: string }>;
};
export type FlowFitView = (options?: FlowFitViewOptions) => unknown;

/** 延迟执行 fitView（等节点/布局渲染完再收视野），返回取消函数可作 effect 清理。 */
export function scheduleFitView(
  fitView: FlowFitView,
  options: FlowFitViewOptions & { delayMs?: number } = {},
): () => void {
  const { delayMs = 0, ...rest } = options;
  const timer = window.setTimeout(() => void fitView(rest), delayMs);
  return () => window.clearTimeout(timer);
}
