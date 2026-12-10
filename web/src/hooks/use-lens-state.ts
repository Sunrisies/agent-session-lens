import { useCallback, useEffect, useRef, useState } from "react";
import {
  describeError,
  fetchState,
  isMockMode,
  triggerRescan,
} from "@/lib/api";
import type { LensState } from "@/types";

const POLL_ACTIVE_MS = 1200;
const POLL_IDLE_MS = 2500;

export type LensStore = {
  state: LensState | null;
  error: string | null;
  booting: boolean;
  refreshing: boolean;
  mock: boolean;
  retry: () => void;
  rescan: () => void;
};

/**
 * 首屏取全量，之后用 `?since=<version>` 轮询；无变化时只在 scanning 变化时更新局部字段，
 * 避免 2700 行表格被无意义的 setState 触发重排。
 */
export function useLensState(): LensStore {
  const [state, setState] = useState<LensState | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [booting, setBooting] = useState(true);
  const [refreshing, setRefreshing] = useState(false);
  const [mock, setMock] = useState(false);
  const [epoch, setEpoch] = useState(0);

  const versionRef = useRef<number | null>(null);
  const scanningRef = useRef(false);

  useEffect(() => {
    scanningRef.current = Boolean(state?.scanning);
  }, [state?.scanning]);

  useEffect(() => {
    let cancelled = false;
    let timer = 0;

    const tick = async () => {
      try {
        const since = versionRef.current;
        const payload = await (since === null ? fetchState() : fetchState(since));
        if (cancelled) return;

        if ("unchanged" in payload) {
          setState((prev) =>
            prev && prev.scanning !== payload.scanning
              ? { ...prev, scanning: payload.scanning }
              : prev,
          );
        } else {
          versionRef.current = payload.version;
          setState(payload);
        }
        setMock(isMockMode());
        setError(null);
      } catch (cause) {
        if (cancelled) return;
        setError(describeError(cause));
      } finally {
        if (!cancelled) {
          setBooting(false);
          setRefreshing(false);
          timer = window.setTimeout(
            () => void tick(),
            scanningRef.current ? POLL_ACTIVE_MS : POLL_IDLE_MS,
          );
        }
      }
    };

    void tick();
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [epoch]);

  const retry = useCallback(() => {
    setError(null);
    setBooting(true);
    setEpoch((value) => value + 1);
  }, []);

  const rescan = useCallback(() => {
    setRefreshing(true);
    scanningRef.current = true;
    setState((prev) => (prev ? { ...prev, scanning: true } : prev));
    void triggerRescan().catch((cause: unknown) => {
      setError(describeError(cause));
      setRefreshing(false);
      setState((prev) => (prev ? { ...prev, scanning: false } : prev));
    });
  }, []);

  return { state, error, booting, refreshing, mock, retry, rescan };
}
