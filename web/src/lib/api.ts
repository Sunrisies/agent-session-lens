import type { AutostartState, DeviceDetail, ScanCommand, ScanProgress, StateResponse } from "@/types";
import type { DevMock } from "@/dev-mock";

export class ApiFailure extends Error {
  readonly status: number | null;

  constructor(message: string, status: number | null = null) {
    super(message);
    this.name = "ApiFailure";
    this.status = status;
  }
}

let usingMock = false;

/** 仅在 DEV 下、且真实接口不可用时才会为 true */
export function isMockMode(): boolean {
  return usingMock;
}

/** 后端把失败原因放在 detail（或 error）字段里，别把整段 JSON 甩给用户。 */
function errorMessage(body: string): string {
  const text = body.trim();
  if (!text) return "";
  try {
    const parsed = JSON.parse(text) as { detail?: unknown; error?: unknown };
    if (typeof parsed.detail === "string" && parsed.detail) return parsed.detail;
    if (typeof parsed.error === "string" && parsed.error) return parsed.error;
  } catch {
    // 不是 JSON 就按原文透出
  }
  return text;
}

/** 公网部署时的 Basic 凭据：存 sessionStorage，关闭标签页即失效。 */
const AUTH_KEY = "asl-basic-auth";

export function hasCachedAuth(): boolean {
  try {
    return Boolean(sessionStorage.getItem(AUTH_KEY));
  } catch {
    return false;
  }
}

export function setCachedAuth(user: string, pass: string): void {
  try {
    sessionStorage.setItem(AUTH_KEY, btoa(`${user}:${pass}`));
  } catch {
    // 隐私模式下 sessionStorage 不可用，忽略即可
  }
}

export function clearCachedAuth(): void {
  try {
    sessionStorage.removeItem(AUTH_KEY);
  } catch {
    // ignore
  }
}

function authHeader(): Record<string, string> {
  try {
    const encoded = sessionStorage.getItem(AUTH_KEY);
    if (encoded) return { Authorization: `Basic ${encoded}` };
  } catch {
    // ignore
  }
  return {};
}

async function getJson<T>(url: string, init?: RequestInit): Promise<T> {
  let response: Response;
  try {
    response = await fetch(url, {
      cache: "no-store",
      ...init,
      headers: { accept: "application/json", ...authHeader(), ...(init?.headers ?? {}) },
      credentials: "same-origin",
    });
  } catch {
    throw new ApiFailure("无法连接本地服务", null);
  }

  if (response.status === 401) {
    throw new ApiFailure("需要登录", 401);
  }
  if (!response.ok) {
    const body = await response.text().catch(() => "");
    throw new ApiFailure(
      errorMessage(body) || `${response.status} ${response.statusText}`,
      response.status,
    );
  }

  try {
    return (await response.json()) as T;
  } catch {
    throw new ApiFailure("接口返回的不是合法 JSON", response.status);
  }
}

async function withDevMock<T>(
  run: () => Promise<T>,
  fallback: (mock: DevMock) => Promise<T>,
): Promise<T> {
  try {
    return await run();
  } catch (error) {
    // import.meta.env.DEV 在生产构建里被静态替换为 false，这段分支连同 mock 模块一起被摇掉
    if (import.meta.env.DEV) {
      try {
        const { devMock } = await import("@/dev-mock");
        usingMock = true;
        return await fallback(devMock);
      } catch {
        /* mock 也失败时抛出原始错误 */
      }
    }
    throw error;
  }
}

export function fetchState(since?: number): Promise<StateResponse> {
  const url = since === undefined ? "/api/state" : `/api/state?since=${since}`;
  return withDevMock(
    () => getJson<StateResponse>(url),
    (mock) => mock.state(since),
  );
}

export function fetchCommand(): Promise<ScanCommand> {
  return getJson("/api/command");
}

export function fetchDeviceDetail(name: string): Promise<DeviceDetail> {
  return getJson(`/api/devices/detail?name=${encodeURIComponent(name)}`);
}

export function fetchHealth(): Promise<{
  ok: boolean;
  version: number;
  scanning: boolean;
  progress: ScanProgress | null;
}> {
  return getJson("/api/health");
}

export function triggerRescan(): Promise<{ ok: boolean }> {
  return withDevMock(
    () => getJson<{ ok: boolean }>("/api/rescan", { method: "POST" }),
    (mock) => mock.rescan(),
  );
}

export function fetchAutostart(): Promise<AutostartState> {
  return withDevMock(
    () => getJson<AutostartState>("/api/autostart"),
    (mock) => mock.autostart(),
  );
}

export function saveAutostart(enabled: boolean): Promise<AutostartState> {
  return withDevMock(
    () =>
      getJson<AutostartState>("/api/autostart", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ enabled }),
      }),
    (mock) => mock.setAutostart(enabled),
  );
}

export function describeError(error: unknown): string {
  if (error instanceof ApiFailure) {
    return error.status ? `${error.message}（HTTP ${error.status}）` : error.message;
  }
  if (error instanceof Error) return error.message;
  return String(error);
}
