import { useEffect, useLayoutEffect, useMemo } from "react";
import { listen } from "@tauri-apps/api/event";
import { createBuddyPlatformScope, type BuddyPlatformScope } from "./platformScope";
import { normalizeBuddyPlatform } from "./checkinRefresh";
import { reportInvokeError } from "../../utils/invokeOrReport";

export function useBuddyPlatformScope(platform: string) {
  const scope = useMemo(createBuddyPlatformScope, [platform]);
  useLayoutEffect(() => {
    scope.activate();
    return () => scope.dispose();
  }, [scope]);
  return scope;
}

/** 后台令牌巡查更新客户端登录态后，通知面板重新加载账号列表与当前账号。 */
export function useBuddyClientTokenEvents(
  platform: string,
  scope: BuddyPlatformScope,
  reload: () => void,
) {
  useEffect(() => {
    const lease = scope.capture();
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void listen<{ platform: string }>("buddy-account-tokens-changed", (event) => {
      if (disposed || !lease.current()) return;
      if (normalizeBuddyPlatform(event.payload.platform) !== normalizeBuddyPlatform(platform)) return;
      reload();
    })
      .then((fn) => {
        if (disposed || !lease.current()) fn();
        else unlisten = fn;
      })
      .catch((error) => reportInvokeError(error, "监听 buddy-account-tokens-changed 事件"));
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [platform, scope, reload]);
}
