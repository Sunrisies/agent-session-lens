import { useCallback, useEffect, useRef, useState } from "react";
import {
  describeError,
  clearCachedAuth,
  fetchCommand,
  fetchHealth,
  fetchState,
  hasCachedAuth,
  isMockMode,
  setCachedAuth,
  triggerRescan,
} from "@/lib/api";
import type { LensState, ScanCommand, ScanProgress } from "@/types";

const POLL_ACTIVE_MS = 1200;
const POLL_IDLE_MS = 2500;

export type ScanRequest = {
  /** 点击下发时的服务端 epoch；undefined 表示尚未下发 */
  targetEpoch: number | null;
  status: "idle" | "pending" | "done" | "failed";
  error: string | null;
  startedAt: number;
};

export type LensStore = {
  state: LensState | null;
  error: string | null;
  booting: boolean;
  refreshing: boolean;
  mock: boolean;
  progress: ScanProgress | null;
  command: ScanCommand | null;
  scanRequest: ScanRequest;
  retry: () => void;
  rescan: () => void;
  dismissScanStatus: () => void;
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
  const [progress, setProgress] = useState<ScanProgress | null>(null);
  const [command, setCommand] = useState<ScanCommand | null>(null);
  const [scanRequest, setScanRequest] = useState<ScanRequest>({
    targetEpoch: null,
    status: "idle",
    error: null,
    startedAt: 0,
  });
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
        try {
          const cmd = await fetchCommand();
          if (!cancelled) setCommand(cmd);
        } catch {
          // 扫描指令是辅助信息，拿不到不影响主数据
        }
        // 扫描进度走独立的 /api/health：它不会因为数据版本没变就被 since 短路掉
        if (scanningRef.current) {
          try {
            const health = await fetchHealth();
            if (!cancelled) setProgress(health.progress);
          } catch {
            // 进度是辅助信息，拿不到就保留上一次的值，不打断主轮询
          }
        } else if (!cancelled) {
          setProgress(null);
        }
        setMock(isMockMode());
        setError(null);
      } catch (cause) {
        if (cancelled) return;
        // 公网部署：服务端要求 Basic 登录。弹一次登录框，凭据存 sessionStorage 后重试。
        const status = (cause as { status?: number }).status;
        if (status === 401 && !hasCachedAuth()) {
          const user = window.prompt("Agent 会话总览 · 用户名", "admin");
          if (user !== null) {
            const pass = window.prompt("密码");
            if (pass !== null) {
              setCachedAuth(user, pass);
              setEpoch((value) => value + 1);
              return;
            }
          }
          clearCachedAuth();
        }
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
    setScanRequest({
      targetEpoch: command?.epoch ?? null,
      status: "pending",
      error: null,
      startedAt: Date.now(),
    });
    void triggerRescan()
      .then(() => {
        // 服务端 epoch 会在下一次 command 轮询里反映出来；
        // 这里主动刷新一次让反馈更快出现。
        void fetchCommand()
          .then((cmd) => setCommand(cmd))
          .catch(() => undefined);
      })
      .catch((cause: unknown) => {
        const message = describeError(cause);
        setError(message);
        setRefreshing(false);
        setScanRequest((prev) => ({ ...prev, status: "failed", error: message }));
        setState((prev) => (prev ? { ...prev, scanning: false } : prev));
      });
  }, [command?.epoch]);

  // 扫描完成情况完全由 command 推导：epoch 已提升且所有已注册设备都跟上目标代次
  useEffect(() => {
    if (scanRequest.status !== "pending" || !command || !scanRequest.targetEpoch) return;
    if (command.epoch <= scanRequest.targetEpoch) return;
    const names = Object.keys(command.devices);
    const allAcked = names.length > 0 && names.every((name) => command.devices[name] >= command.epoch);
    if (allAcked) {
      setScanRequest((prev) => ({ ...prev, status: "done" }));
      setRefreshing(false);
    }
  }, [command, scanRequest]);

  const dismissScanStatus = useCallback(() => {
    setScanRequest({ targetEpoch: null, status: "idle", error: null, startedAt: 0 });
  }, []);

  return { state, error, booting, refreshing, mock, progress, command, scanRequest, retry, rescan, dismissScanStatus };
}
