# Agent 会话总览（agent-session-lens）

把本机上所有 AI 编码 agent 的会话汇总到一张表：每个会话的正文体积、落盘占用、工作区大小、token 用量、创建时间，一眼看出谁在吃磁盘。

只读、本地、不联网。扫描时以只读模式打开对方数据库，不写入任何数据源。

![界面](docs/screenshot.png)

## 支持的数据源

| Agent | 存储位置 |
|---|---|
| mimocode / MiMo | `~/.local/share/mimocode/mimocode.db`（SQLite） |
| opencode | `~/.local/share/opencode/opencode.db`（SQLite） |
| kilo | `~/.local/share/kilo/kilo.db`（SQLite） |
| Codex | `~/.codex/sessions/<年>/<月>/<日>/rollout-*.jsonl[.zst]` |
| Gemini CLI | `~/.gemini/tmp/<项目>/chats/session-*.jsonl` |
| DeepSeek dsh | `~/.dsh/sessions/<项目>/session-<uuid>/session.v4.jsonl.zstd` |
| Pi | `~/.pi/agent/sessions/<项目>/<时间>_<uuid>.jsonl` |
| Qoder | `~/.qoder/projects/<slug>/<uuid>.jsonl` |
| Cline | `<VS Code globalStorage>/saoudrizwan.claude-dev/tasks/<epoch_ms>/` |
| Claude Code | `~/.claude/projects/<slug>/<uuid>.jsonl` |

前三个共用同一套 opencode 系 schema，因此共用一个适配器。找不到的源会显示为「未发现」并给出期望路径，不会静默隐藏。

## 三个体积口径（互不重叠）

- **对话正文**：会话内容的精确字节。SQLite 源是 `message.data + part.data`；Codex 的 `.zst` 取解压后字节。
- **实际落盘**：JSONL 源就是文件大小（Codex 为压缩后大小）；SQLite 源因为整库被所有会话共享、物理上无法拆分，按「整库 × 该会话正文占比」分摊，属估算。
- **工作区占用**：会话工作目录的递归大小。同一路径只计一次，其余会话标记为共享。

## token 口径

- SQLite 源：会话内每条 message 的 `input + output + reasoning`
- Pi / Cline：各自按每条回复、每轮对话记录的用量
- Codex：rollout 结束时写下的**线程累计值**。同一线程会被切成多个 rollout 文件，直接相加会高估约 3 倍，因此汇总时按 `thread_id` 取最大值
- DeepSeek dsh：每条 `assistant/message` 的 `usage.totalTokens`
- Gemini / Qoder / Claude：这些来源本身不记录 token，界面会写明

## 公网部署实例

当前线上实例：<https://al.sunrise1024.top/>（用户名 `admin` / 密码 `sunrise2026`）。

- 服务端跑在 `proxy.sunrise1024.top` 那台 Ubuntu 24.04 上，systemd 常驻，只监听 `127.0.0.1:7878`（`--bind 0.0.0.0` 供同机 Caddy 容器经 docker0 网关访问）
- 现有 Caddy 容器负责 80/443 与 Let's Encrypt 自动签发，`al.sunrise1024.top` 反代到 `172.17.0.1:7878`
- 树莓派以 agent 模式跑 systemd 经 `https://al.sunrise1024.top` 上报，设备名 `pi-sunrise`；Windows 本机也以 agent 模式上报，设备名 `windows-pc`
- 当前共两台设备。页面顶部有设备 tab：默认「全部设备」是首页总览（全局 KPI + 全设备表格）；点某台设备 tab 显示该设备专属的会话数/正文/落盘/工作区/token 五项指标与只属于它的会话表。表格本身也有「设备」列和设备筛选 chips。
- 网页端 Basic 登录由 Rust 服务自身校验（`ASL_WEB_USER` / `ASL_WEB_PASS`），agent 上报走独立的 `X-Agent-Token`

服务端重启后设备数据会短暂归零（上报快照存在内存里），等客户端下一个 5 分钟周期重新上报即恢复。

## 中心服务端 + 采集客户端

同一个二进制既是服务端也是客户端。中心端汇总本机数据 + 各终端上报的数据，合并成一张表（新增「设备」列和设备筛选）。

**中心服务端**（需要展示的机器）：

```bash
agent-session-lens --serve --token 你的令牌
```

**终端采集客户端**（树莓派、其它电脑）：

```bash
agent-session-lens --agent https://al.sunrise1024.top --token 你的令牌
```

- 客户端复用与服务端完全相同的扫描逻辑（支持全部 10 个数据源），扫完把整份快照 POST 到服务端的 `/api/ingest`
- `--token` 必填；服务端设了 token 后，没有 token / token 错误的请求一律 401
- 客户端不再定时扫描：只轮询服务端扫描代次，网页点「重新扫描」时才扫一次并上报（首次启动会先上报一次基线数据）
- 也可用环境变量 `ASL_SERVER` / `ASL_TOKEN` 代替命令行
- 设备名默认取主机名，可用 `ASL_DEVICE=pi-livingroom` 覆盖
- 上报上限 32 MB（2933 个会话约 1.5 MB）；其它 API 仍是 1 MB
- `GET /api/devices` 返回各设备的会话数、体积、token 与最后上报时间
- HTTPS 上报已支持：agent 检测到 `https://` 时调用系统 curl 发送（两端都需装 curl，无需 Rust TLS 依赖）

服务端与客户端的开机自启方式不变：Windows 注册表 / Linux XDG / macOS LaunchAgent。agent 模式下建议配合 `--service` 用 systemd 常驻。

## 运行

**Linux / 树莓派一键安装**（自动选静态 musl 版本，不依赖 glibc）：

```bash
curl -fsSL https://raw.githubusercontent.com/Sunrisies/agent-session-lens/main/scripts/install.sh | sh
# 想装成 systemd 服务常驻：
curl -fsSL .../install.sh | sh -s -- --service
```

服务只监听 `127.0.0.1`，远程查看用 SSH 隧道：

```bash
ssh -N -L 7878:127.0.0.1:7878 -p <端口> <用户>@<主机>
# 然后本地浏览器打开 http://127.0.0.1:7878/
```

**或者手动**：从 Releases 下载对应平台的压缩包，解压后直接运行单个可执行文件（约 3 MB，前端已内嵌，不需要额外文件）：

```bash
./agent-session-lens            # 启动并打开浏览器，默认 http://127.0.0.1:7878/
./agent-session-lens --port 8000 --no-open
./agent-session-lens --once     # 扫描一次，结果以 JSON 打到 stdout
./agent-session-lens --install-autostart   # 开机自启（Windows 注册表 / Linux XDG / macOS LaunchAgent）
./agent-session-lens --remove-autostart
```

首次启动会全量扫描（会话正文、数据库体积、工作区目录），本机 2800 个会话约 1～2 分钟；结果写入缓存，之后启动秒开，后台每 5 分钟增量重扫。

## 从源码构建

需要 Rust 1.85+ 与 Node 20+：

```bash
cd web && npm ci && npm run build && cd ..
cargo build --release
```

`build.rs` 会把前端产物嵌入二进制；如果 `web/dist` 不存在，它会自动执行 `npm install && npm run build`（设 `ASL_SKIP_WEB_BUILD=1` 可跳过）。

Rust 依赖只有四个：`rusqlite`（bundled SQLite）、`serde`、`serde_json`、`zstd`。HTTP 服务用标准库自己写，没有 tokio / axum。

## 跨平台构建

`.github/workflows/release.yml` 会构建 6 个目标：

| 目标 | 适用 |
|---|---|
| `linux-x64` | 普通 x86_64 Linux |
| `linux-arm64` | 树莓派 64 位系统 / arm64 服务器 |
| `linux-armv7` | 树莓派 32 位系统 |
| `macos-arm64` | Apple Silicon |
| `macos-x64` | Intel Mac |
| `linux-x64-musl` | 任意 x86_64 Linux（静态链接，不依赖 glibc） |
| `linux-arm64-musl` | 树莓派 64 位 / arm64（静态链接） |
| `linux-armv7-musl` | 树莓派 32 位（静态链接） |
| `windows-x64` | Windows |

arm 目标用 `cross` 交叉编译。打 `v*` 标签会自动创建 Release 并附上全部产物。

## 已知限制

- **未支持**：Cursor、GitHub Copilot Chat、腾讯 coding-copilot、kilo-code 扩展（VS Code 版）。这些的会话存在 VS Code 的 `state.vscdb` / globalStorage 里，格式未逆向。
- Windows 产物依赖 MSVC 运行时（`VCRUNTIME140.dll`），常规系统都有；需要完全零依赖可自行加 `+crt-static` 编译。
- Linux 有两种产物：`*-musl` 是**完全静态链接**（不依赖 glibc，任何发行版都能跑，推荐）；`*-gnu` 要求 glibc ≥ 2.18（Ubuntu 18.04+ / Debian 10+）。
- 无桌面的服务器（如树莓派）请用 `--service` 装 systemd 服务；界面里那个「开机自启」开关走的是 XDG autostart，只在桌面会话里生效。
- 工作区体积有 6 小时缓存，详情里会显示「统计于 N 前」；未成功统计的目录 30 分钟后重试。
- macOS 的 LaunchAgent 与 `open` 分支未在真机验证过，Linux 与 Windows 已实测。
