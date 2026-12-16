---
feature: agent-session-lens
status: delivered
updated: 2026-12-10
source: feat/v1
---

# Agent 会话总览（agent-session-lens）

## Report

**What was built** — 一个只读的本地 Web 应用，单 exe 内嵌前端：启动后扫描本机 6 个 agent 数据源，把 2681 个会话汇总成一张可排序 / 搜索 / 按源筛选的表格，按「对话正文 / 实际落盘 / 工作区占用」三层口径展示体积；点行打开详情（part 类型分解、模型、token、创建更新时间、工作区路径、承载库或文件，均带复制）；顶部可手动重扫、切换深浅主题，设置面板提供开机自启开关（写入 HKCU Run 键）与数据源状态。

**Verification**

- `cargo test`：PASS，27 passed / 0 failed（含 JSONL 解析、时间换算、标题清洗、id 唯一性、workspace 去重、Origin 校验、Gemini 分解、Codex token 取值与不可读文件等回归用例）
- `cargo build --release`：PASS，单 exe 3.0 MB；内嵌前端哈希与 `web/dist` 一致
- `npx tsc --noEmit`（web/）：PASS，无输出
- `npm run build`（web/）：PASS，js 428.73 kB（gzip 135.79）/ css 38.66 kB（gzip 7.87）
- `--once` 真实数据（2681 会话）：冷启动 69.6 s、热启动 6.4 s；`(source,id)` 唯一 2681/2681
- 口径一致性：每个 SQLite 源 Σ`store_bytes` 与整库字节严格相等（diff 0）；Σ会话 `workspace_bytes` 与汇总一致；Σ`breakdown` ≤ `payload_bytes` 全部成立；`workspace_state` 无 `pending` 残留
- HTTP：`/api/health`、`/api/state`（1.52 MB）、`/api/state?since=<当前版本>` 返回 `unchanged`、`/api/rescan` 后版本自增（实测 8.2 s 内完成）、`/api/autostart` GET/POST 与注册表实际值一致且能删除；跨站 Origin → 403、1.1 MB body → 413、`/api/stats` → 404、深链接 → 404
- 浏览器走查（Playwright，真实后端）：100 行/页与分页 101–200、搜索 `rust` 得 77 行且全部命中、来源筛选 147 行全为 codex、创建时间升降序、详情面板三层体积与分解、自启开关与注册表同步、主题切换写入 localStorage、滚动时表头粘在 52 px、1600 px 无横向溢出、480 px 时表格在容器内横向滚动

**交付后核对** — `verify_accuracy.py`（Python 直接读原始数据源重算）34 项全部通过：三个 SQLite 库的逐会话正文/消息数/parts/tokens 精确、`Σstore_bytes == db_bytes` 无漏账；Codex 147 个文件的落盘字节全部精确、抽样 13 个文件解压后正文字节完全一致、时间戳与 cwd 零误差；Gemini 1804 个文件全部对齐；128 个工作区目录中 126 个字节完全相等，另 2 个因快照后目录内容变动（文件 mtime 晚于统计时刻）而不同；15 个 denied 目录确认均无法统计。

## [S1] Problem

本机同时装着多个 AI 编码 agent：MiMo Desktop/MiMoCode、opencode、kilo、Codex、Gemini CLI、Claude Code。每家的会话都存在自己的一套目录和格式里（SQLite 库 / JSONL 文件 / zstd 压缩的 rollout），互相不可见。结果是：

- 无法回答"我总共有多少会话"，只能分别打开每个工具的界面各看一遍。
- 无法回答"这些会话一共吃掉多少磁盘"，而实测差距极大：opencode 对话正文 127 MB，但整库 1.2 GB；会话工作区目录单独就有 6.8 GB。
- 无法回答"哪个会话最占地方、什么时候建的"，而单个会话最大已到 29 MB 正文 / 64 MB rollout 文件。

需要的是一个只读、本地、跨 agent 的统一视图：一屏列出全部会话，带体积、创建时间、来源、工作区，并且能按体积排序找出真正的空间大户。

## [S2] Design

### S2.1 进程形态与技术边界

单个 Rust 二进制 `agent-session-lens`，把 React 前端构建产物内嵌进去，一个 exe 即完整工具。

- HTTP 服务用 `std::net::TcpListener` + 每连接一个线程（本地单用户，并发连接数极小），不引入 tokio / axum / hyper。扫描线程用 `catch_unwind` 兜住，避免一次 panic 让后台永久停摆。
- 外部依赖只允许四个，且每个都有不可替代的理由：
  - `rusqlite`（feature `bundled`）：标准库无法读 SQLite，这是核心数据源。
  - `serde` + `serde_json`：message/part 的 `data` 列、Codex/Gemini/Claude 的 JSONL 全是 JSON。
  - `zstd`：Codex 的 140 个 rollout 是 `.jsonl.zst`，不解压就拿不到会话元数据。
- 时间格式化交给前端，后端只传 epoch 毫秒；前端用简单的补零格式化，不为此引入日期库。
- 静态资源在 `build.rs` 里遍历 `web/dist/`，生成 `include_bytes!` 表编进二进制；`dist` 缺失时 build.rs 自动调用 npm 构建。

运行模式：`--serve`（默认，端口 7878，占用则 7879…7888 顺延）、`--once`（扫描一次，JSON 打到 stdout，供测试与脚本用）、`--install-autostart`、`--remove-autostart`、`--open`、`--port N`、`--delayed`（启动前先等 15 秒，供开机自启使用，见 S2.8）。

release 构建启用 `windows_subsystem = "windows"`，开机自启时不闪控制台窗口，日志写入 `%LOCALAPPDATA%\agent-session-lens\app.log`；调试构建保留控制台，`--once` 的标准输出只在调试构建可见。

### S2.2 数据源发现

按 `%USERPROFILE%` 环境变量推导路径，不硬编码用户名。每个源独立探测，探测失败或格式不符时该源以 `status: missing | error` 出现在界面，不静默隐藏。

| source_id | 路径 | 类型 |
|---|---|---|
| `mimocode` | `~/.local/share/mimocode/mimocode.db` | SQLite（opencode 系 schema） |
| `opencode` | `~/.local/share/opencode/opencode.db` | SQLite（同 schema） |
| `kilo` | `~/.local/share/kilo/kilo.db` | SQLite（同 schema） |
| `codex` | `~/.codex/sessions/<YYYY>/<MM>/<DD>/rollout-*.jsonl[.zst]` | JSONL |
| `gemini` | `~/.gemini/tmp/<project>/chats/session-*.jsonl` | JSONL（`$set` 增量补丁格式） |
| `dsh`（DeepSeek） | `~/.dsh/sessions/<slug>/session-<uuid>/session.v4.jsonl.zstd` | zstd JSONL |
| `pi` | `~/.pi/agent/sessions/<slug>/<时间>_<uuid>.jsonl` | JSONL |
| `qoder` | `~/.qoder/projects/<slug>/<uuid>.jsonl` | JSONL |
| `cline` | `%APPDATA%\Code\User\globalStorage\saoudrizwan.claude-dev\tasks\<epoch_ms>\`（3 个 JSON 文件） | JSON 目录 |
| `claude` | `~/.claude/projects/<slug>/<uuid>.jsonl` | JSONL |

只读保证：SQLite 一律以 `file:<path>?mode=ro` 打开并设 `busy_timeout=2000`。读取方不应写对方的库；若因 WAL 恢复失败则降级为该源 `error`，不重试写入。

### S2.3 会话记录契约

`GET /api/state` 返回：

```json
{
  "version": 1723,
  "scanning": false,
  "scanned_at": 1796870813644,
  "duration_ms": 4210,
  "totals": { "sessions": 2681, "payload_bytes": 0, "store_bytes": 0, "workspace_bytes": 0, "tokens": 0 },
  "sources": [ { "id": "opencode", "label": "opencode", "kind": "sqlite",
                 "root": "C:\\...\\opencode.db", "status": "ok",
                 "sessions": 534, "db_bytes": 1281600000, "payload_bytes": 133632000, "tokens": 0,
                 "workspace_bytes": 0, "note": null } ],
  "sessions": [
    { "id": "ses_ffe5f330f57cbffe", "source": "mimocode",
      "title": "这个项目目前存在什么问题？",
      "directory": "D:\\orca\\daili\\sensenova-proxy",
      "created_at": 1796123456789, "updated_at": 1796870813644,
      "messages": 1358, "parts": 7300,
      "payload_bytes": 13504304, "store_bytes": 34750000, "workspace_bytes": 812000,
      "workspace_state": "measured", "workspace_measured_at": 1796870813644,
      "models": ["claude-opus-4-8"], "tokens": 1234567, "thread_id": null,
      "archived": false, "parent_id": null,
      "breakdown": { "tool": 11200000, "text": 1200000, "reasoning": 70000, "file": 0 },
      "locator": "C:\\Users\\hover\\.local\\share\\mimocode\\mimocode.db" }
  ]
}
```

字段口径：

- `payload_bytes`：会话正文的精确字节，等于该会话所有 `message.data` + `part.data` 的 UTF-8 字节数（`length(cast(data as blob))`，用字符数会少算中文）；JSONL 源为文件字节数，Codex 的 `.zst` 取解压后字节数。
- `store_bytes`：会话在源存储里的实际占地。JSONL 源精确（就是文件字节数，Codex 为压缩后大小）；SQLite 源为“整库字节 × 该会话 payload 占比”，属估算，UI 必须标注。整库字节含 `-wal`。
- `workspace_bytes`：`directory` 递归大小。`workspace_state` 取值 `measured` / `shared`（同一目录已被别的会话计入，本会话显示 0 但标记为共享）/ `denied`（无权限、或是盘符根目录、或文件数超 150 万）/ `pending`。
- `workspace_measured_at`：该体积的测量时刻。工作区有 6 小时缓存，界面必须显示"统计于 N 前"，否则用户会把旧值当成现值。
- `tokens`：SQLite 源取 `message.data.tokens` 的 input+output+reasoning 之和；Codex 取最后一个 `token_count` 的值，**该值是线程累计而非本文件增量**（同一线程被切成多个 rollout 时分段会重复），所以汇总必须按 `thread_id` 去重；Gemini / Claude 为 null。
- `thread_id`：Codex 取首行 `session_meta.payload.session_id`，其余源为 null。`totals.tokens` 由各源汇总值相加，Codex 部分已按线程取最大值。
- `id`：SQLite 源用会话主键；JSONL 源用**相对数据源根目录的路径**（去扩展名），这是唯一能保证跨文件唯一的选择。

### S2.4 空间口径与去重

三层指标并列显示，缺一不可，因为它们的量级和含义完全不同（本机实测：opencode 正文 127 MB、整库 1.2 GB、全部工作区 6.8 GB）。

工作区目录去重规则：按规范化后的绝对路径（小写、去尾斜杠）建表，第一个遇到该目录的会话（按 `updated_at` 降序）取得 `measured` 与字节数，其余同目录会话标 `shared` 且不计入总量，保证汇总不与明细矛盾。

### S2.5 各源字段映射

SQLite 族（`mimocode` / `opencode` / `kilo` 共用）：`session.title`、`session.directory`、`session.time_created`、`session.time_updated`、`session.time_archived`、`session.parent_id`；会话聚合 `count(message)` / `count(part)` / `sum(length(data))`；`breakdown` 按 `json_extract(part.data,'$.type')` 分组；`models` 取 `message.data.modelID` 去重。

Codex：逐文件流式解码（`.jsonl.zst` 走 zstd），首行 `type=session_meta` 取 `payload.cwd` 与 `payload.timestamp`；`updated_at` 取文件 mtime；模型取首个 `event_msg.thread_settings_applied.thread_settings.model`；tokens 取最后一个 `payload.type=token_count` 的 `info.total_token_usage.total_tokens`；标题取首个 `response_item` 且 `payload.role=user` 的 `content[].text`（清洗注入块后）；`parts` 为行数，`messages` 为 `payload.type=message` 的行数。

Gemini：首行给 `startTime` / `lastUpdated`；工作区取同项目目录下的 `.project_root` 内容；标题取首个 `type=user` 的 `content[].text`（会剥掉 `<session_context>` 块，桩会话因此回落到“目录名（无标题会话）”）；`messages` 取 `$set.messages` 数组长度的最大值。

Claude Code：逐行 JSON，`cwd`、`timestamp`、首条 `type=user` 的 `message.content` 文本作标题；文件按行流式统计，不整体载入内存。

### S2.6 缓存与增量刷新

缓存文件 `%LOCALAPPDATA%\agent-session-lens\cache.json`，只含派生数据，可随时删除。

- SQLite payload 聚合以 `(路径, 文件大小, mtime)` 为失效键；键未变则直接复用，避免每次启动都扫 194 MB 的 `part` 表。
- 工作区目录大小缓存 6 小时 TTL，且 `updated_at` 变化时强制重算。
- 未成功统计（目录不存在/无权限/文件过多）的结果只缓存 30 分钟就重试：实测有一个可读目录因为一次失败被缓存成 `denied`，6 小时内一直显示"未统计"。
- 启动流程：先用缓存内容渲染首屏（此时 `version` 为 0，表示本进程还没有完成过扫描），后台线程全量重扫完成后 `version` 变成扫描时间戳，前端轮询 `/api/state?since=<version>` 取新数据。
- 后台每 5 分钟自动增量重扫一次；UI 右上角提供手动刷新。

### S2.7 HTTP 接口

| 方法 | 路径 | 说明 |
|---|---|---|
| GET | `/api/state?since=N` | `since` 等于当前 `version` 时返回 `{"unchanged": true}`，否则完整快照 |
| POST | `/api/rescan` | 触发后台重扫，立即返回 |
| GET | `/api/autostart` | `{"enabled": bool, "task": "AgentSessionLens"}` |
| POST | `/api/autostart` | body `{"enabled": bool}`，写入或移除 HKCU Run 键 |
| GET | `/api/health` | `{"ok": true, "version": N}` |
| POST | `/api/quit` | 退出进程（release 是 GUI 子系统，没有控制台可 Ctrl+C） |
| GET | `/*` | 内嵌静态资源；未知路径返回 404，没有前端路由所以不做 SPA 回落 |

仅监听 `127.0.0.1`，不做鉴权，但所有 POST 都要求 `Origin` 缺失或指向本机（`127.0.0.1` / `localhost` / `[::1]`），否则返回 403 —— 挡住任意网页对 localhost 发起的 CSRF。请求行、请求头、请求体分别限制 8 KB / 32 KB / 1 MB，超限返回 400/431/413。

### S2.8 开机自启（按平台实现）

三个平台各用各自的标准机制，都不需要管理员/root 权限：

| 平台 | 机制 | 路径 |
|---|---|---|
| Windows | HKCU 注册表 Run 键（`reg.exe`） | `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\AgentSessionLens` |
| Linux | XDG autostart | `~/.config/autostart/agentsessionlens.desktop` |
| macOS | LaunchAgent + `launchctl load` | `~/Library/LaunchAgents/com.agentsessionlens.app.plist` |

`GET /api/autostart` 会带上 `mechanism` 字段说明当前平台的实现方式，设置面板直接显示它，不写死 Windows 文案。

Windows 分支用用户级注册表 Run 键，纯 `std::process::Command` 调 `reg.exe`：

- 写入：`reg add HKCU\Software\Microsoft\Windows\CurrentVersion\Run /v AgentSessionLens /t REG_SZ /d "\"<exe 绝对路径>\" --serve --delayed --no-open" /f`
- 查询：`reg query HKCU\...\Run /v AgentSessionLens`，退出码 0 视为已启用
- 删除：`reg delete HKCU\...\Run /v AgentSessionLens /f`

原计划用 `schtasks /SC ONLOGON`，但本机普通权限下 `schtasks /Create` 直接返回 `Access is denied`（已验证最小参数与带 `/RU` 两种写法均被拒），因此改用 HKCU Run 键：同样是登录时启动、同样不需要管理员权限，且不需要命令行包装（避免 flash 控制台窗口）。计划任务能提供的“延迟 15 秒”改由程序内的 `--delayed` 参数实现。Linux / macOS 分支同样把延迟放进程序内。

写操作是幂等的：执行后重新读一次注册表状态，只要达到期望状态就返回成功（例如删除一个不存在的值时 `reg` 返回非 0 也不算失败）。

### S2.9 错误与边界

- 源不存在：界面显示为“未发现”，仍需展示路径，方便用户确认是不是装到别处了。
- JSONL 源的会话 id 取相对路径（见 S2.3），因为 Gemini 的所有文件共用一个 `sessionId`、Codex 同一线程的多个 rollout 分段也会复用 id；用相对路径才能保证全局唯一，否则前端列表 key 冲突会导致行渲染错乱。
- 单个 JSONL 行解析失败：跳过该行继续解析后面的行；存在解析失败的文件数会写进源摘要的 `note`。SQLite 源同理，`json_extract` 一律用 `iif(json_valid(data), …)` 包住，一行坏 JSON 不会让整个源变成 error。
- zst 解码失败：会话记录仍然保留（id、文件大小、mtime 可用），标题标注“文件无法解析”，明细里没有模型与时间。
- 目录无权限、是盘符根/根目录、文件数超过 40 万、或者压根没有记录工作区路径：`workspace_state=denied`（含义是“没有可统计的对象”），不中断整体扫描。子目录读不了只跳过子目录，不否定整体结果。
- 扫描互斥：同一时刻只允许一个扫描线程，重扫请求在扫描中时被合并；扫描线程用非毒化锁，避免一次 panic 让服务永久卡在 scanning。

### S2.10 跨平台与打包

二进制是单文件、前端内嵌，运行时不依赖 `web/dist`、`node_modules` 或任何 DLL（SQLite 与 zstd 均编译进二进制）。真正的运行时依赖只有系统 CRT（Windows 上是 MSVC 运行时，Linux/macOS 上是系统 libc）。

平台差异集中在四处，都已用 `cfg` 分开：

- 自启：Windows 注册表 / Linux XDG / macOS LaunchAgent（见 S2.8）
- 打开浏览器：`cmd /C start` / `xdg-open` / `open`
- 路径归一化：Windows 大小写不敏感且反斜杠，Unix 保持原样；危险目录判定在 Windows 排除 `C:` 盘符根，在 Unix 排除 `/`
- 缓存目录：Windows 用 `%LOCALAPPDATA%`，Unix 用 `$XDG_STATE_HOME` 或 `~/.local/share`
- Cline 数据目录：`%APPDATA%\Code\...` / `~/.config/Code/...` / `~/Library/Application Support/Code/...`

`.github/workflows/release.yml` 在 tag（`v*`）或手动触发时构建 6 个目标：`linux-x64`、`linux-arm64`（树莓派 64 位）、`linux-armv7`（树莓派 32 位）、`macos-arm64`、`macos-x64`、`windows-x64`，并上传 tar.gz / zip；打 tag 时自动创建 Release。arm 目标用 `cross` 交叉编译，Intel Mac 在 arm64 runner 上交叉编译（不依赖已下线的 macos-13）。CI 里前端单独构建并用 `ASL_SKIP_WEB_BUILD=1` 阻止 `build.rs` 重复调用 npm——cross 的容器里没有 node。


### S2.11 扫描进度

扫描是串行的（10 个数据源 + 工作区体积，共 11 步），首次全量扫描可能持续一两分钟。后端在 `scan_all_with()` 里每完成一步就通过独立 Mutex 发布 `Progress { percent, stage }`，`GET /api/health` 返回它（空闲时为 null）。百分比是粗粒度的（9% / 18% / … / 90% / 100%），不追求精确；工作区体积这一步内部再细分两级，避免长时间停在同一个数字上。

前端 `useLensState` 在扫描期间额外轮询 `/api/health` 取进度（因为主状态接口的 `?since=` 在数据版本未变时会短路，拿不到进度），顶栏显示「百分比 + 当前阶段 + 进度条」。扫描期间表格保留旧数据不清空。

### S2.12 中心服务端与采集客户端

同一二进制两种角色。`--serve`（默认）是中心服务端：扫描本机 + 接收各终端上报 + 合并展示；`--agent <url> --token <token> [--interval 秒]` 是采集客户端：复用全部扫描逻辑，扫完把完整 `State` 以 `AgentReport { device, reported_at, state }` POST 到 `/api/ingest`。

- 认证：服务端 `--token` 设置后，POST 上报必须带 `X-Agent-Token` 头，缺失或错误返回 401；未设 token 的旧单机模式不受影响。GET 接口保持无鉴权（本地只读）
- 上报体上限单独设为 32 MB（2933 会话约 1.5 MB），其它 POST 仍是 1 MB
- 设备名取主机名（`/etc/hostname` / `COMPUTERNAME`），可用 `ASL_DEVICE` 覆盖
- `App.devices: BTreeMap<device, AgentReport>` 存放各设备最新快照；`GET /api/devices` 返回设备摘要（会话数/体积/token/最后上报时间）
- `merge_state()` 把本机快照与各设备快照合成：`SessionRecord.device` 标出来源设备，会话 id 加 `device:` 前缀避免跨设备撞 key；`sources` 按来源累加，`totals` 为所有设备之和
- 前端：会话表新增「设备」列与设备筛选 chips（设备数 > 1 时出现），搜索也匹配设备名；单行数据不变

## [S3] Out of Scope

- Cursor、Qoder、Trae、Copilot 的会话（格式需逐个逆向，本版只留适配器接口）。
- 会话正文全文检索（mimocode 自己已有 `history_fts`，本工具不复刻）。
- 任何写操作：删除会话、清理空间、导出会话内容。
- 上传、联网、多机聚合。
- 非 Windows 平台的自动启动实现。

## Tasks

- [x] T1: 搭骨架 —— Cargo 工程 + Vite/React/Tailwind/shadcn 前端，`--once` 能输出空结构 JSON — acceptance: `cargo build` 与 `npm run build` 均通过，`--once` 输出合法 JSON (covers: S2.1)
- [x] T2: HTTP 服务与内嵌静态资源 — acceptance: 启动后浏览器访问 127.0.0.1:7878 打开前端壳，`/api/health` 返回 200 (covers: S2.1, S2.7) (depends: T1)
- [x] T3: SQLite 族适配器覆盖 mimocode/opencode/kilo — acceptance: `--once` 输出的三个源会话数与本机实测 163/534/33 一致 (covers: S2.2, S2.3, S2.5) (depends: T2)
- [x] T4: Codex 适配器含 zst 解码 — acceptance: 147 个 rollout 全部出现在结果里，`.zst` 会话能取到 cwd 与时间 (covers: S2.2, S2.5) (depends: T3)
- [x] T5: Gemini CLI 适配器 — acceptance: 1804 个 session 文件全部列出，工作区来自 `.project_root` (covers: S2.5) (depends: T3)
- [x] T6: Claude Code 适配器 — acceptance: 目录为空时源状态正常显示为空而非报错；放入样例 jsonl 后能解析出标题/时间/工作区 (covers: S2.5, S2.9) (depends: T3)
- [x] T7: 三层空间指标 + 工作区目录并行扫描与去重 — acceptance: 汇总的 workspace_bytes 与明细之和一致，同目录多会话只计一次 (covers: S2.4) (depends: T3)
- [x] T8: 缓存与增量刷新 — acceptance: 二次启动 `duration_ms` 明显低于首次，`/api/state?since=` 在无变化时返回 `unchanged` (covers: S2.6) (depends: T7)
- [x] T9: 前端汇总卡片、会话表格（排序/搜索/按源筛选）、详情面板与体积可视化 — acceptance: 能按 payload 降序排列并看到各源占比，点击行打开详情 (covers: S2.3, S2.4)
- [x] T10: 开机自启开关（后端 + 设置面板） — acceptance: 开关打开后 `reg query ...Run /v AgentSessionLens` 退出码为 0，关闭后该值不存在 (covers: S2.8)
- [x] T12: 补齐 Pi / Qoder / Cline 三个源 — acceptance: 各自会话数与文件数一致，Pi/Cline 的 token 与独立重算相等 (covers: S2.2, S2.5)
- [x] T11: 解析器单元测试 + 真实环境自检 — acceptance: `cargo test` 全绿；release 构建后用浏览器实走一遍主流程并记录证据

## Journey log

- 探查发现 mimocode / opencode / kilo 用的是同一套 opencode 系 SQLite schema（`session`/`message`/`part`），因此三个源共用一个适配器，而不是三份实现。
- opencode 整库 1.2 GB 而 `part` 正文只有 127 MB：差额来自 `session_message` 表的同内容副本（181 MB）、索引与空闲页。这证实“正文”和“实际落盘”必须拆成两个指标，任何只报一个数字的设计都会误导用户。
- 会话体积的主要来源是 `tool` 类型 part（mimocode 119 MB / opencode 104 MB，占 70% 以上），不是用户对话本身。所以详情里必须给出 part 类型分解，否则用户不知道该清什么。
- `~/.claude/projects` 当前为空（历史上 36 个会话已被导入 mimocode 库，`external_import` 表里留有原始路径）。Claude 适配器按公开格式实现，靠单元测试样例覆盖，无法靠实机数据验证。
- 计划任务方案撞墙：本机普通权限下 `schtasks /Create /SC ONLOGON` 直接返回 `Access is denied`（最小参数与带 `/RU` 都已验证），遂改为 HKCU 的 Run 键，延迟改由程序内 `--delayed` 承担。这说明“登录自启”这类需求要先验证权限，再谈实现方式。
- 首次自检发现严重契约缺陷：JSONL 源用文件内的 `sessionId` 当会话 id，但 Gemini 的 1804 个文件共用一个 `a2a-server`、Codex 同一线程的多个 rollout 分段也复用 id，2681 条记录只有 843 个唯一键。前端用 `${source}:${id}` 当 React key，重复 key 导致表格行不回收（界面显示 130 行而数据只有 100 行）。修复方式是把 JSONL 源的 id 改成相对路径。教训：跨源聚合时，任何“看起来像主键”的字段都要先验证唯一性。
- 后端曾在成功响应里把提示文案塞进 `detail`，而前端把非空 `detail` 一律当作失败原因，于是开关成功却显示“变更失败”。`detail` 的语义固定为失败原因，成功时留空。
- 独立审查又抓出四个真问题，全部已修：①Gemini 的 `breakdown` 在 `for item in items` 里累加整行字节，一行塞几十条消息时分解量被放大约 N 倍（改为每行只计一次，并补回归测试）；②Codex 的 `tokens` 被 `is_none()` 守卫住，取到的是第一个 `token_count` 而不是最后的累计值（改为一直覆盖，补双 token_count 测试）；③zst 解码失败时整个会话被丢弃，违反 S2.9（改为保留一条只有文件信息的记录，标题标“文件无法解析”）；④`/api/quit`、`/api/rescan`、`/api/autostart` 这类 POST 端点没有来源校验，任意网页都能对 127.0.0.1 发起 CSRF（加 Origin 校验，顺带删掉未被使用的 `/api/stats`，并给请求行/头/体加上限）。
- 「字节分解」这类指标的通用教训：分解必须按“容器行”计价，一行里有多少个条目都不能重复计入整行长度，否则明细会超过总量，而这正是用户最不信任的一类错误。
- 交付后做了一次独立数据核对（`verify_accuracy.py`）：用 Python 直接读原始数据源重算，与工具输出逐条比对。口径本身是正确的（SQLite 逐会话字节/条数/tokens 精确、Codex 解压字节与时间戳零误差、128 个工作区目录逐个吻合），但抓到三个真问题：①`denied` 结果被缓存 6 小时，导致一个完全可读的目录（548,555 个小文件 / 30.8 MB）长期显示“未统计”；②40 万文件的上限过低，正好把这种碎文件目录挡在外面；③`build.rs` 没有声明 `web/dist` 为依赖，前端产物换哈希后 `cargo build` 直接报“找不到文件”。三处都已修复，文件上限提到 150 万。
- 核对过程反复踩到的教训：**快照类工具的数字永远比“现在”旧**。本对话每分钟都在往 mimocode.db 写，任何对比都会差几 MB。正确做法是区分“快照后被写入导致的增长”和“算错”，而不是拿绝对相等当判据。
- 顺带把工作区的新鲜度暴露出来（`workspace_measured_at`）：6 小时缓存下，用户看到 5.07 GB 时需要知道这是 5 分钟前量的还是 5 小时前量的。
- 用户指出漏了「pi agent 这种」。去扫机器才发现真正的问题是**源清单是写死的**：本机还有 `~/.pi`（97 会话 / 1.10 亿→11 亿 token）、`~/.qoder/projects`（16 会话）、Cline 的 VS Code globalStorage（51 个任务 / 2.15 亿 token）。三个都已接入，源从 6 个变 9 个（2844 个会话）。
- Cline 的 `~/.cline/data/db/sessions.db` 是空的，真正的任务在 `%APPDATA%\Code\User\globalStorage\saoudrizwan.claude-dev\tasks\`；同一个 agent 可能有多套存储，判断「有没有数据」不能只看一个路径。
- 仍未支持：Copilot（github.copilot-chat 32.9 MB）、kilo-code 扩展（15.7 MB）、腾讯 coding-copilot（11.5 MB）都存在 VS Code 的 state.vscdb / globalStorage 里，Cursor 的会话也在 state.vscdb 的 JSON blob 中。README/文档里如实标注，不假装覆盖。

- 用户要求打包到 mac / Linux / 树莓派，这暴露出代码里有四处 Windows 硬编码（注册表自启、`cmd /c start`、路径转小写+反斜杠、`%LOCALAPPDATA%`）。都改成按平台分支后，用 WSL 里的 Rust 真编了一份 Linux 二进制并实跑：health 200、内嵌前端 200、9 个源正确报 missing、XDG 自启文件写入与删除都正常。这一步说明“能编译”不等于“能跑”，跨平台必须先真跑一次。
- 顺带发现 Unix 上缓存会写到 `~/AppData/Local`（因为之前直接 fallback 到 Windows 路径），已按 XDG 修正。
- 首次发布到 GitHub 时 CI 暴露了两个问题：①`util::fallback_title` 的断言写死了 `D:\...`，`Path::file_name` 在 Linux 上不认反斜杠，Linux 测试必然红——跨平台项目的测试也必须按平台取样例；②矩阵里用 `macos-14` 请求 arm64 macOS runner，这个账号直接拿不到，三个 macOS job 未分配 runner 就被取消，注解是 `The configuration 'macos-14-arm64-us-default' is not supported`。改用单个 `macos-latest` job 内部交叉编译两个架构后通过。
- 另一个 CI 细节：产物名带版本号（`agent-session-lens-v0.1.0-macos-arm64.tar.gz`），但上传步骤的 glob 写成了 `agent-session-lens-macos-*.tar.gz`，构建成功却“没有产物可上传”。上传路径一定要按最终文件名写。
- 发布后逐个验证产物又发现一个跨平台陷阱：`actions-rust-cross` 在「目标架构=宿主架构」时会**跳过容器**直接调 cargo，于是 linux-x64 用了 runner 自带的 glibc 2.35，产物要求 `GLIBC_2.34`（Ubuntu 20.04 / Debian 11 直接起不来），而同一套流程编的 arm64/armv7 只要 2.18。加 `force-use-cross: true` 后三种架构统一到 2.18。教训：交叉编译工具链的“自动优化”会静默改变产物的兼容下限，必须拿 `objdump -T | grep GLIBC` 验一遍。
- 这也是“CI 全绿”不等于“产物可用”的实例：那一轮 workflow 八个 job 全绿、Release 也建好了，但其中一个包的 glibc 要求是老发行版跑不起来的。
- 用户问「dsh 好像没有计算进去」——确实漏了：DeepSeek 的 dsh agent 把会话存在 `~/.dsh/sessions/**/session.v4.jsonl.zstd`，87 个会话约 20 亿 token（`assistant/message.data.usage.totalTokens`）。zstd 压缩、消息类型命名（user/message、assistant/message）都与其它源不同，独立核对逐文件一致。源变成 10 个。
- 同时用户要求扫描时有粗进度：加了 11 步的 `Progress` 并通过 `/api/health` 暴露。实测进度从 9% 一路走到 100%，工作区那步（最耗时、约 50~90 秒）内部再分两级；浏览器上确认百分比、阶段名、条宽同步更新，且扫描期间旧数据没有被清空。

- 用户要求「终端设备统计数据并透传到服务端展示，服务端也支持自己统计」。选型时确认：同一二进制加 `--agent` 模式、合并一张表加设备列筛选、Token + 定时 POST。这三点让服务端与客户端共用全部扫描逻辑，避免代码重复。
- 端到端测试里修了三个真 bug：agent 用 `read_to_string` 等 EOF 导致 10054（改为按 Content-Length 读）；上报 JSON 1.5MB 被 1MB body 上限挡住（ingest 单独放宽到 32MB）；单机设备名是 unknown（改为主机名）。实测两个 agent + 服务端本机共 8799 会话聚合正确，浏览器设备列与筛选均工作。
- 树莓派真机验证 agent 模式又抓到一个 bug：agent 启动时若缓存为空会直接上报 0 会话的快照，而不是先扫描。已改为首次空缓存强制全量扫描再上报，实测从 0 变成 2934 个会话。
- 又一个只在 systemd 下暴露的 bug：systemd unit 里没有 HOME 环境变量，home() 回退到当前目录（/），于是找不到 ~/.pi，上报 0 会话。改为 Unix 上从 /etc/passwd 按 USER 查真实 home。

- 在用户真实环境完成跨设备部署：Windows 本机作中心服务端（`7878`），树莓派（aarch64 / Debian 13）用 musl 静态包以 agent 模式跑 systemd 服务，经 SSH 反向隧道（`8388`）上报。最终服务端聚合 3058 会话 / 99.4 亿 token，其中 `pi-sunrise` 124 个真实会话（如 `/home/hover/mavlink` 的 Pi 会话），浏览器设备列与筛选均正确。
- 这条链路连续抓出四个只在真实环境暴露的 bug：agent 冷启动空缓存上报 0 会话、systemd 没有 HOME 导致找不到 `~/.pi`、读 HTTP 响应等 EOF 触发 10054、上报体 1.5MB 被 1MB 上限拒绝。每个都是先看到异常现象再定位，而不是靠静态审查。
- 公网部署要求提供网页登录：给 Rust 服务加 `--web-user / --web-pass`（或 `ASL_WEB_USER / ASL_WEB_PASS`），Basic Auth 只保护网页与读接口，agent 上报仍走 `X-Agent-Token`。实现中发现 header 名 "Authorization:" 是 14 字节，解析时误用 13 导致永远匹配不上，加单测后定位并修正。
- agent 的 HTTPS 上报：标准库无 TLS，改为在 https 分支把 body 写临时文件后调用系统 curl（两端都有，零新 Rust 依赖）。实测从 Windows 客户端经公网 `https://al.sunrise1024.top` 上报 2935 会话 HTTP 200。
- 线上部署拓扑：`proxy.sunrise1024.top`（Ubuntu 24.04，已有 Caddy 容器管 80/443）上，`al.sunrise1024.top` 由 Caddy 自动签 Let's Encrypt 证书并反代到宿主机 `172.17.0.1:7878`；中心服务端以 systemd 跑，`--bind 0.0.0.0` 仅对容器网关可达，网页 Basic 登录 admin/sunrise2026，上报 token 独立校验。踩坑：Caddyfile 是 bind mount，sed 原地替换会 Resource busy，必须用 tee 覆盖；容器内 `127.0.0.1` 指向容器自身，反代宿主机服务要用 docker0 网关 IP。
- 401 Basic 挑战响应最初把 header 和 body 拼在同一行且 Content-Length 算错，curl 还能容忍但 Chromium 直接报 ERR_EMPTY_RESPONSE。改为分别写 header/body 并用 body 实际长度后浏览器正常弹出登录框。
- 前端补 Basic 登录态：URL 里带凭据不会自动加到 XHR，所以检测 401 时弹一次登录框，凭据存 sessionStorage，后续 fetch 带 Authorization 头。关闭标签页即失效。
- 最终公网部署验证：`https://al.sunrise1024.top/` 浏览器打开 → 401 登录 → 显示 pi-sunrise 的 124 个真实会话。过程中又修了两个只在浏览器暴露的问题：401 响应格式（Chromium 报 ERR_EMPTY_RESPONSE）、URL 带凭据不会自动加到 XHR（前端加登录态与 prompt）。服务端重启后设备快照短暂归零属预期（内存态，等下个上报周期）。
- 用户要求「加 tab 页，每个设备消耗清楚，首页统计所有设备」：新增设备视图 —— 顶部 tab 行（全部设备 + 每设备），首页保留全局 KPI/来源条/全设备表；点某设备 tab 调 `/api/devices/detail?name=` 拉该设备详情，显示该设备专属五项指标卡（会话/正文/落盘/工作区/token）与只属于它的会话表。踩坑：`State` 结构体没加 `devices` 字段，导致 `/api/state` 不返回设备列表、前端 tab 栏不渲染；补上并在 `merge_state()` 填充后正常。
- 用户要求「扫描由服务端触发，不要客户端自己定时扫」：改为代次（epoch）驱动。服务端 `/api/rescan` 递增 `scan_epoch`（初始 1），客户端轮询轻量 `GET /api/command` 拿到 epoch，只有 epoch 大于本地已完成值才扫一次并上报；上报带 epoch，服务端记入 `device_epochs`，前端在设备 tab 上用绿/橙点显示该设备是否已响应本次扫描。实测两次点 rescan（epoch 2/3）客户端都在 10~20 秒内响应。agent 不再有 `--interval` 参数。
- `/api/command` 必须免 Basic 认证：agent 只带上报 token、不带网页密码，否则轮询拿到 401 文本而非代次 JSON，解析失败。
- 公网部署下 `POST /api/rescan` 被 CSRF 防护拦成 403（Origin 是公网域名，而判断只认 127.0.0.1/localhost）。改为「Origin 的 host 与请求 Host 头一致即同源」，公网按钮恢复正常。
- Windows 上「一直闪终端」的根因不是 agent 本体（它是 GUI 子系统无窗口），而是它每 10 秒轮询/上报时启动的 `curl.exe` 子进程默认会新建控制台窗口。所有 `Command::new` 调用统一加 `CREATE_NO_WINDOW`（0x08000000）后消失。
- 最终版的 Windows 静默方案：不再调用 curl 子进程（GUI 进程拉控制台子进程会闪窗，且实测 curl 在网络抖动时 60s 超时看起来像卡死）；改用 native-tls crate 直连 HTTPS（Windows=Schannel），零子进程、零窗口。同时保留 CREATE_NO_WINDOW 给 cmd 打开浏览器那一处。排查中一度误判「日志不新增=卡住」，实际是服务端 epoch 未变化、agent 本就无新指令可打印。
- v0.4.6 最终验证：Windows agent 连续 30 秒密集采样，终端窗口出现 0 次、curl 子进程出现 0 秒、进程窗口句柄 0；同时收到 epoch=4 指令并在约 2 分钟内完成扫描上报（工作区 6.8GB）。之前一度误判 native-tls「卡住」，其实是 epoch 未变化且 agent 在无新指令时本就不打印日志。
- 用户反馈「手动扫描没有成功失败提示」：新增前端 scanRequest 状态（idle/pending/done/failed）与扫描横幅。点击后显示「扫描指令已下发，等待设备响应」+ 每台设备的等待/完成图标；全部响应后显示「扫描完成 · N/N 台设备已上报」并给出「知道了」按钮；下发失败显示错误原文与「重试」。完成状态完全由 /api/command 的 epoch 与 devices 推导，无需改后端。线上实测 0/1 等待 → 1/1 完成闭环正常。
- 用户反馈布局太挤（KPI+数据源+设备 tab+两层筛选全平铺，会话表被挤到屏幕下方）：改为设备优先 —— 顶部一行 CompactSummary（会话/正文/落盘/工作区/token 五个小数字 + 明细展开），KPI 卡与数据源状态收进「明细」折叠区；来源 chips 默认只显示前 4 个 + 「+N」展开，设备 chips 合并同一行。实测会话表顶部从约 550px 降到 235px，第一屏可见会话行数翻倍；明细与 +N 展开交互均验证通过。
- Mac 上有个会话的 cwd 就是 `$HOME`，递归遍历整个用户主目录导致扫描长时间卡死（CPU 0%、semaphore_wait）。`is_dangerous()` 增加判断：工作区等于用户主目录本身即跳过统计标 denied。Windows 盘符根、Unix 根目录同样处理。
- Mac 上反复「扫描中但不上报」的最终根因：某个会话的 cwd 就是 `$HOME`，递归遍历整个用户主目录会长时间卡死（CPU 0%、semaphore_wait）。`is_dangerous()` 排除主目录本身后，Mac 手动脚本 30 秒内上报 184 会话。按用户选择，Mac 改为手动启动脚本 `~/.local/bin/agent-session-lens/start.sh`（launchd 自启在后台上下文网络/权限问题反复，已移除）。
