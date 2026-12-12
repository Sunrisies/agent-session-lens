import io

p = "src/http.rs"
s = io.open(p, encoding="utf-8").read()

s = s.replace('''use crate::model::{Health, State, Unchanged};''',
              '''use crate::model::{AgentReport, DeviceInfo, Health, State, Unchanged};''', 1)

s = s.replace('''    pub progress: Mutex<Option<crate::scan::Progress>>,
    pub cv: Condvar,
    pub scanning: AtomicBool,
}''', '''    pub progress: Mutex<Option<crate::scan::Progress>>,
    pub cv: Condvar,
    pub scanning: AtomicBool,
    /// agent 模式：本机只扫描并上报，不提供前端与聚合接口
    pub agent_mode: bool,
    /// 服务端上报令牌（agent 模式为发送方 token）
    pub token: String,
    /// 中心服务端收到的各设备快照
    pub devices: Mutex<std::collections::BTreeMap<String, AgentReport>>,
}''', 1)

s = s.replace('''    pub fn new(cache: Cache, initial: State) -> Arc<Self> {
        Arc::new(Self {''', '''    pub fn new(cache: Cache, initial: State) -> Arc<Self> {
        Self::with_mode(cache, initial, false, String::new())
    }

    pub fn with_mode(cache: Cache, initial: State, agent_mode: bool, token: String) -> Arc<Self> {
        Arc::new(Self {''', 1)

s = s.replace('''            progress: Mutex::new(None),
            cv: Condvar::new(),
            scanning: AtomicBool::new(false),
        })''', '''            progress: Mutex::new(None),
            cv: Condvar::new(),
            scanning: AtomicBool::new(false),
            agent_mode,
            token,
            devices: Mutex::new(std::collections::BTreeMap::new()),
        })''', 1)

# 在 POST /api/rescan 之前插入 ingest / devices
anchor = '''        ("POST", "/api/rescan") => {'''
ingest = '''        ("POST", "/api/ingest") => {
            // agent 模式不接收上报；中心端校验 token
            if app.agent_mode || app.token.is_empty() {
                send(&mut stream, "404 Not Found", "text/plain; charset=utf-8", b"not found");
                return;
            }
            if !header_value(&request_headers(&request_line, &reader), "x-agent-token")
                .is_some_and(|v| v == app.token)
            {
                send(&mut stream, "401 Unauthorized", "text/plain; charset=utf-8", b"invalid token");
                return;
            }
            match serde_json::from_slice::<AgentReport>(&body) {
                Ok(report) => {
                    let device = report.device.clone();
                    let version = report.state.version;
                    lock(&app.devices).insert(device.clone(), report);
                    *lock(&app.wake) = true;
                    app.cv.notify_one();
                    log(&format!("收到设备 {device} 的上报（{version}）"));
                    send_json(&mut stream, 200, &serde_json::json!({ "ok": true }));
                }
                Err(err) => send_json(
                    &mut stream,
                    400,
                    &serde_json::json!({ "error": format!("上报格式错误：{err}") }),
                ),
            }
        }
        ("GET", "/api/devices") => {
            let list: Vec<DeviceInfo> = lock(&app.devices)
                .values()
                .map(|report| DeviceInfo {
                    name: report.device.clone(),
                    last_report: report.reported_at,
                    sessions: report.state.totals.sessions,
                    payload_bytes: report.state.totals.payload_bytes,
                    store_bytes: report.state.totals.store_bytes,
                    workspace_bytes: report.state.totals.workspace_bytes,
                    tokens: report.state.totals.tokens,
                })
                .collect();
            send_json(&mut stream, 200, &list);
        }
'''
assert anchor in s
s = s.replace(anchor, ingest + anchor, 1)
io.open(p, "w", encoding="utf-8", newline="\n").write(s)
print("http.rs ingest 路由已插入（headers 辅助函数待补）")
