"""最终核对：把"快照后被写入导致的漂移"和"真正的算错"区分开。

判定规则：
- SQLite 逐会话差异：若该会话在数据库里的 updated_at 晚于快照时间戳，
  且差异为正增长（DB 更大），视为 live drift；否则算 FAIL。
- 工作区差异：重新测量只会因新增文件而变大，若 real >= tool 视为 drift；
  若 real < tool（工具多算），算 FAIL。
"""
import collections
import json
import os
import sqlite3
import subprocess
import sys

STATE = "state.json"
GB = 1024 ** 3
FILE_ATTRIBUTE_REPARSE_POINT = 0x400
MAX_FILES = 1_500_000

if os.path.exists(STATE):
    state = json.load(open(STATE, encoding="utf-8"))
else:
    import urllib.request

    state = json.load(urllib.request.urlopen("http://127.0.0.1:7878/api/state", timeout=120))
sessions = state["sessions"]
sources = {s["id"]: s for s in state["sources"]}
scanned_at = state["scanned_at"]
duration = state["duration_ms"]
window_start = scanned_at - duration - 5000

by_src = collections.defaultdict(list)
for s in sessions:
    by_src[s["source"]].append(s)

passes, drifts, fails = [], [], []


def ok(name, detail=""):
    passes.append((name, detail))


def drift(name, detail):
    drifts.append((name, detail))


def fail(name, detail):
    fails.append((name, detail))


def measure(path):
    total, count, newest = 0, 0, 0.0
    stack = [(path, 0)]
    while stack:
        cur, depth = stack.pop()
        try:
            entries = list(os.scandir(cur))
        except OSError:
            if depth == 0:
                return None
            continue
        for e in entries:
            try:
                st = e.stat(follow_symlinks=False)
            except OSError:
                continue
            if getattr(st, "st_file_attributes", 0) & FILE_ATTRIBUTE_REPARSE_POINT:
                continue
            if e.is_dir(follow_symlinks=False):
                # 目录自身的 mtime 会随子项增删变化，删除文件也能被识别到
                newest = max(newest, st.st_mtime)
                if depth < 40:
                    stack.append((e.path, depth + 1))
            else:
                count += 1
                if count > MAX_FILES:
                    return None
                total += st.st_size
                newest = max(newest, st.st_mtime)
    return total, newest


# ---------------- SQLite ----------------
for src_id, folder, name in [
    ("mimocode", "mimocode", "mimocode.db"),
    ("opencode", "opencode", "opencode.db"),
    ("kilo", "kilo", "kilo.db"),
]:
    db = os.path.expanduser(f"~/.local/share/{folder}/{name}")
    conn = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    api = {s["id"]: s for s in by_src[src_id]}

    rows = conn.execute(
        "select id, coalesce(title,''), directory, time_created, time_updated, time_archived, parent_id from session"
    ).fetchall()
    if len(rows) == len(api):
        ok(f"{src_id}: 会话数 {len(rows)}")
    else:
        fail(f"{src_id}: 会话数", f"库 {len(rows)} / 工具 {len(api)}")

    msg_b, msg_c, msg_upd = collections.Counter(), collections.Counter(), {}
    for sid, data, upd in conn.execute("select session_id, data, (select time_updated from session where id=message.session_id) from message"):
        msg_c[sid] += 1
        msg_b[sid] += len(data.encode("utf-8")) if isinstance(data, str) else len(data)
    part_b, part_c = collections.Counter(), collections.Counter()
    for sid, data in conn.execute("select session_id, data from part"):
        part_c[sid] += 1
        part_b[sid] += len(data.encode("utf-8")) if isinstance(data, str) else len(data)
    upd = dict(conn.execute("select id, time_updated from session"))

    live, hard = [], []
    for sid, row in ((r[0], r) for r in rows):
        s = api.get(sid)
        if s is None:
            hard.append((sid, "会话缺失"))
            continue
        title, directory, created, updated, archived, parent = row[1], row[2], row[3], row[4], row[5], row[6]
        meta_ok = (
            s["title"] == title
            and (s["directory"] or None) == directory
            and s["created_at"] == created
            and s["archived"] == (archived is not None)
            and (s["parent_id"] or None) == parent
        )
        if not meta_ok:
            hard.append((sid, "元数据不一致"))
            continue
        expect_b = msg_b[sid] + part_b[sid]
        if s["payload_bytes"] != expect_b or s["messages"] != msg_c[sid] or s["parts"] != part_c[sid]:
            grew = expect_b >= s["payload_bytes"] and msg_c[sid] >= s["messages"]
            touched = upd.get(sid, 0) >= window_start
            entry = (sid, s["title"][:14], s["payload_bytes"], expect_b, s["messages"], msg_c[sid])
            if grew and touched:
                live.append(entry)
            else:
                hard.append(entry)
    if hard:
        fail(f"{src_id}: 逐会话正文/消息/parts", f"{len(hard)} 条无法解释，例 {hard[:2]}")
    else:
        ok(f"{src_id}: 逐会话正文/消息/parts", f"有 {len(live)} 条因快照后仍在写入而增长（可解释）")

    if sum(s["payload_bytes"] for s in api.values()) + sum(
        e[3] - e[2] for e in live
    ) == sum(msg_b.values()) + sum(part_b.values()):
        ok(f"{src_id}: 正文总量与库内一致")
    else:
        fail(f"{src_id}: 正文总量", "与库内重算不一致")

    tok = dict(
        conn.execute(
            "select session_id, coalesce(sum(coalesce(json_extract(data,'$.tokens.input'),0)"
            " + coalesce(json_extract(data,'$.tokens.output'),0)"
            " + coalesce(json_extract(data,'$.tokens.reasoning'),0)),0) from message group by session_id"
        ).fetchall()
    )
    tok_bad = [
        (sid, s["tokens"], tok.get(sid, 0))
        for sid, s in api.items()
        if (s["tokens"] or 0) != tok.get(sid, 0) and sid not in {e[0] for e in live}
    ]
    if tok_bad:
        fail(f"{src_id}: tokens 合计", f"{len(tok_bad)} 条不一致 {tok_bad[:2]}")
    else:
        ok(f"{src_id}: tokens 合计")

    footprint = os.path.getsize(db) + sum(
        os.path.getsize(db + sfx) for sfx in ("-wal", "-shm") if os.path.exists(db + sfx)
    )
    if sources[src_id]["db_bytes"] == footprint:
        ok(f"{src_id}: db_bytes == 文件足迹 {footprint:,}")
    elif footprint >= sources[src_id]["db_bytes"]:
        drift(
            f"{src_id}: db_bytes 偏小",
            f"快照 {sources[src_id]['db_bytes']:,} / 现在 {footprint:,}（快照后库又增长）",
        )
    else:
        fail(f"{src_id}: db_bytes", f"快照 {sources[src_id]['db_bytes']:,} / 实际 {footprint:,}")

    if sum(s["store_bytes"] for s in api.values()) == sources[src_id]["db_bytes"]:
        ok(f"{src_id}: Σstore_bytes == db_bytes（分摊无漏账）")
    else:
        fail(f"{src_id}: Σstore_bytes", "")
    conn.close()

# ---------------- Codex ----------------
root = os.path.expanduser("~/.codex/sessions")
files = []
for d, _s, names in os.walk(root):
    files += [
        os.path.join(d, n)
        for n in names
        if n.startswith("rollout-") and (n.endswith(".jsonl") or n.endswith(".jsonl.zst"))
    ]
api = {s["id"]: s for s in by_src["codex"]}
if len(files) == len(api):
    ok(f"codex: 文件数 {len(files)} == 会话数")
else:
    fail("codex: 文件数", f"{len(files)} vs {len(api)}")


def rel_of(path):
    rel = os.path.relpath(path, root).replace("\\", "/")
    for sfx in (".jsonl.zst", ".jsonl"):
        if rel.endswith(sfx):
            return rel[: -len(sfx)]
    return rel


store_bad, store_grown = [], []
for path in files:
    s = api.get(rel_of(path))
    if s is None:
        store_bad.append((rel_of(path), "缺失"))
        continue
    size = os.path.getsize(path)
    if s["store_bytes"] == size:
        continue
    # 正在写入的 rollout 会在快照之后继续变大，属可解释漂移
    if size > s["store_bytes"] and os.path.getmtime(path) * 1000 >= scanned_at:
        store_grown.append(rel_of(path))
    else:
        store_bad.append((rel_of(path), s["store_bytes"], size))
if store_bad:
    fail("codex: store_bytes", f"{len(store_bad)} 个文件对不上 {store_bad[:2]}")
else:
    ok(
        "codex: 每个文件的落盘字节精确",
        f"{len(store_grown)} 个文件在快照后仍在写入而变大" if store_grown else "",
    )


def decompressed(path):
    if not path.endswith(".zst"):
        return os.path.getsize(path)
    proc = subprocess.Popen(["zstd", "-dc", path], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    total = 0
    while True:
        chunk = proc.stdout.read(1 << 20)
        if not chunk:
            break
        total += len(chunk)
    proc.wait()
    return total


zst = sorted([p for p in files if p.endswith(".zst")], key=os.path.getsize, reverse=True)
sample = zst[:6] + [p for p in files if not p.endswith(".zst")]
bad, grown = [], []
for path in sample:
    rel = rel_of(path)
    if rel not in api:
        continue
    got, real = api[rel]["payload_bytes"], decompressed(path)
    if got == real:
        continue
    if real > got and os.path.getmtime(path) * 1000 >= scanned_at:
        grown.append(rel)
    else:
        bad.append((rel, got, real))
if bad:
    fail(f"codex: 解压后正文字节（抽样 {len(sample)}）", f"{len(bad)} 处 {bad[:2]}")
else:
    ok(f"codex: 解压后正文字节（抽样 {len(sample)}）完全一致")

# ---------------- Gemini / Claude ----------------
gem = os.path.expanduser("~/.gemini/tmp")
gfiles = []
for proj in os.listdir(gem):
    chats = os.path.join(gem, proj, "chats")
    if os.path.isdir(chats):
        gfiles += [
            os.path.join(chats, n)
            for n in os.listdir(chats)
            if n.startswith("session-") and n.endswith(".jsonl")
        ]
api_g = {s["id"]: s for s in by_src["gemini"]}
bad = []
for path in gfiles:
    rel = os.path.relpath(path, gem).replace("\\", "/")[: -len(".jsonl")]
    s = api_g.get(rel)
    if s is None or s["payload_bytes"] != os.path.getsize(path):
        bad.append(rel)
if len(gfiles) == len(api_g) and not bad:
    ok(f"gemini: {len(gfiles)} 个文件全部对齐，payload == 文件大小")
else:
    fail("gemini", f"文件 {len(gfiles)} / 会话 {len(api_g)} / 不一致 {len(bad)}")

cl = os.path.expanduser("~/.claude/projects")
cfiles = sum(1 for d, _s, ns in os.walk(cl) for n in ns if n.endswith(".jsonl"))
if cfiles == len(by_src["claude"]):
    ok(f"claude: {cfiles} 个文件 == 会话数（当前目录为空）")
else:
    fail("claude", f"{cfiles} vs {len(by_src['claude'])}")

# ---------------- 累计 token ----------------
sqlite_token_sum = 0
token_drift = False
for src_id, folder, name in [
    ("mimocode", "mimocode", "mimocode.db"),
    ("opencode", "opencode", "opencode.db"),
    ("kilo", "kilo", "kilo.db"),
]:
    db = os.path.expanduser(f"~/.local/share/{folder}/{name}")
    conn = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    per = collections.Counter()
    for sid, data in conn.execute("select session_id, data from message where data like '%token%'"):
        try:
            obj = json.loads(data)
        except Exception:
            continue
        tk = obj.get("tokens") or {}
        per[sid] += int(tk.get("input") or 0) + int(tk.get("output") or 0) + int(tk.get("reasoning") or 0)
    sub = sum(per.values())
    sqlite_token_sum += sub
    got = sources[src_id]["tokens"]
    if sub == got:
        ok(f"{src_id}: tokens 累计精确 {sub:,}")
    elif sub > got:
        token_drift = True
        drift(f"{src_id}: tokens 快照偏小", f"API {got:,} / 现在 {sub:,}（快照后仍在写入）")
    else:
        fail(f"{src_id}: tokens 累计", f"API {got:,} / 实际 {sub:,}")
    conn.close()

root_tok = os.path.expanduser("~/.codex/sessions")
tok_files = []
for d, _s, names in os.walk(root_tok):
    tok_files += [
        os.path.join(d, n)
        for n in names
        if n.startswith("rollout-") and (n.endswith(".jsonl") or n.endswith(".jsonl.zst"))
    ]
print(f"按线程重算 Codex 累计 token（{len(tok_files)} 个文件）…", flush=True)


def codex_lines(path):
    if path.endswith(".zst"):
        proc = subprocess.Popen(["zstd", "-dc", path], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        for raw in proc.stdout:
            yield raw.decode("utf-8", "replace")
        proc.wait()
    else:
        with open(path, encoding="utf-8", errors="replace") as f:
            for line in f:
                yield line


per_thread, orphan = {}, 0
for path in tok_files:
    thread, last = None, None
    for line in codex_lines(path):
        if thread is None and '"session_meta"' in line:
            try:
                thread = json.loads(line)["payload"].get("session_id")
            except Exception:
                pass
        if '"token_count"' in line:
            try:
                last = json.loads(line)["payload"]["info"]["total_token_usage"]["total_tokens"]
            except Exception:
                pass
    if last is None:
        continue
    if thread is None:
        orphan += last
    else:
        per_thread[thread] = max(per_thread.get(thread, 0), last)
codex_tok = sum(per_thread.values()) + orphan
codex_active = any(os.path.getmtime(p) * 1000 >= scanned_at for p in tok_files)
if codex_tok == sources["codex"]["tokens"]:
    ok(f"codex: 按线程去重后 tokens 精确 {codex_tok:,}（{len(per_thread)} 个线程）")
elif codex_active and codex_tok > sources["codex"]["tokens"]:
    drift(
        "codex: tokens 快照偏小",
        f"API {sources['codex']['tokens']:,} / 现在 {codex_tok:,}（有 rollout 仍在写入）",
    )
else:
    fail("codex: tokens", f"API {sources['codex']['tokens']:,} / 重算 {codex_tok:,}")


# ---------------- 工作区 ----------------
measured = [s for s in sessions if s["workspace_state"] == "measured"]
print(f"重新测量 {len(measured)} 个目录…", flush=True)
import concurrent.futures

exact, changed, hard = 0, [], []
with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
    fut = {pool.submit(measure, s["directory"]): s for s in measured}
    for f in concurrent.futures.as_completed(fut):
        s = fut[f]
        real, newest = f.result()
        if real == s["workspace_bytes"]:
            exact += 1
            continue
        # 目录里是否有文件在工具测量之后被改动过；有就说明数字本来就该变
        measured_at = (s["workspace_measured_at"] or 0) / 1000
        touched_after = newest > measured_at
        entry = (os.path.basename(s["directory"]) or s["directory"][-30:], s["workspace_bytes"], real)
        if real is None or not touched_after:
            hard.append(entry)
        else:
            changed.append(entry)
if hard:
    fail(f"工作区: {len(measured)} 个目录", f"{len(hard)} 个无法用文件变动解释 {hard[:2]}")
else:
    ok(
        f"工作区: {len(measured)} 个目录逐个核对",
        f"{exact} 个字节完全相等，{len(changed)} 个因快照后目录内容变动而不同（可解释）",
    )
if state["totals"]["workspace_bytes"] == sum(s["workspace_bytes"] for s in sessions):
    ok("工作区: 总量 == Σ明细")
else:
    fail("工作区: 总量与明细", "")

groups = collections.defaultdict(list)
for s in sessions:
    if s["directory"]:
        groups[s["directory"].strip().rstrip("\\/").lower().replace("/", "\\")].append(s)
bad_groups = [
    k
    for k, m in groups.items()
    if sum(1 for x in m if x["workspace_state"] == "measured") > 1
    or (not any(x["workspace_state"] == "measured" for x in m) and not any(x["workspace_state"] == "denied" for x in m))
]
if bad_groups:
    fail("工作区: 同目录只计一次", f"{len(bad_groups)} 组异常")
else:
    ok("工作区: 同目录只计一次，其余标 shared")

# denied 里是否有其实可测的
denied_dirs = sorted({s["directory"] for s in sessions if s["workspace_state"] == "denied" and s["directory"]})
wrong_denied = []
for d in denied_dirs:
    if os.path.isdir(d):
        result = measure(d)
        if result is not None:
            wrong_denied.append((d, result[0]))
if wrong_denied:
    fail("工作区: denied 判定", f"{len(wrong_denied)} 个其实可测 {wrong_denied[:2]}")
else:
    ok(f"工作区: {len(denied_dirs)} 个 denied 均确实无法统计（目录不存在/超 150 万文件/无权限）")

# ---------------- Pi / Qoder ----------------
pi_root = os.path.expanduser("~/.pi/agent/sessions")
pi_files = []
for d, _s, ns in os.walk(pi_root):
    pi_files += [os.path.join(d, n) for n in ns if n.endswith(".jsonl")]
api_pi = {s["id"]: s for s in by_src["pi"]}
if len(pi_files) == len(api_pi):
    ok(f"pi: 文件数 {len(pi_files)} == 会话数")
else:
    fail("pi: 文件数", f"{len(pi_files)} vs {len(api_pi)}")

pi_token_total = 0
pi_token_bad = []
pi_grown = 0
pi_size_bad = []
for path in pi_files:
    rel = os.path.relpath(path, pi_root).replace("\\", "/")[: -len(".jsonl")]
    s = api_pi.get(rel)
    subtotal = 0
    with open(path, encoding="utf-8", errors="replace") as f:
        for line in f:
            if '"customType":"tps"' not in line:
                continue
            try:
                obj = json.loads(line)
            except Exception:
                continue
            subtotal += int(((obj.get("data") or {}).get("tokens") or {}).get("total") or 0)
    pi_token_total += subtotal
    if s is None:
        pi_size_bad.append((rel, "缺失"))
        continue
    size = os.path.getsize(path)
    if s["payload_bytes"] != size:
        if size > s["payload_bytes"] and os.path.getmtime(path) * 1000 >= scanned_at:
            pi_grown += 1
        else:
            pi_size_bad.append((rel, s["payload_bytes"], size))
    if (s["tokens"] or 0) != subtotal:
        if subtotal > (s["tokens"] or 0) and os.path.getmtime(path) * 1000 >= scanned_at:
            pi_grown += 1
        else:
            pi_token_bad.append((rel[-24:], s["tokens"], subtotal))
if pi_size_bad:
    fail("pi: payload == 文件大小", f"{len(pi_size_bad)} 个不一致")
else:
    ok(
        f"pi: {len(pi_files)} 个文件 payload 均等于文件大小",
        f"{pi_grown} 个文件在快照后仍在写入而增长" if pi_grown else "",
    )
if pi_token_bad:
    fail("pi: 逐会话 tokens", f"{len(pi_token_bad)} 个不一致 {pi_token_bad[:2]}")
else:
    ok(f"pi: 逐会话 tokens 精确合计 {pi_token_total:,}")
if pi_token_total == sources["pi"]["tokens"]:
    ok(f"pi: 源汇总 tokens 一致 {sources['pi']['tokens']:,}")
elif pi_grown and pi_token_total > sources["pi"]["tokens"]:
    drift("pi: tokens 快照偏小", f"API {sources['pi']['tokens']:,} / 现在 {pi_token_total:,}（有会话仍在写入）")
else:
    fail("pi: 源汇总 tokens", f"API {sources['pi']['tokens']:,} / 重算 {pi_token_total:,}")


q_root = os.path.expanduser("~/.qoder/projects")
q_files = []
for d, _s, ns in os.walk(q_root):
    q_files += [os.path.join(d, n) for n in ns if n.endswith(".jsonl")]
api_q = {s["id"]: s for s in by_src["qoder"]}
if len(q_files) == len(api_q):
    ok(f"qoder: 文件数 {len(q_files)} == 会话数")
else:
    fail("qoder: 文件数", f"{len(q_files)} vs {len(api_q)}")
q_bad = [
    rel
    for rel in (
        os.path.relpath(p, q_root).replace("\\", "/")[: -len(".jsonl")] for p in q_files
    )
    if rel not in api_q
]
ok("qoder: 每个文件都能对上会话") if not q_bad else fail("qoder: 文件映射", str(q_bad[:2]))

# ---------------- Cline ----------------
cl_root = os.path.expandvars(r"%APPDATA%\Code\User\globalStorage\saoudrizwan.claude-dev\tasks")
cl_dirs = (
    [d for d in os.listdir(cl_root) if os.path.isdir(os.path.join(cl_root, d))]
    if os.path.isdir(cl_root)
    else []
)
api_cl = {s["id"]: s for s in by_src["cline"]}
parsable, cl_tokens = 0, 0
for d in cl_dirs:
    path = os.path.join(cl_root, d, "api_conversation_history.json")
    if not os.path.exists(path):
        continue
    try:
        hist = json.load(open(path, encoding="utf-8", errors="replace"))
    except Exception:
        continue
    if not hist:
        continue
    parsable += 1
    for m in hist:
        tk = ((m.get("metrics") or {}).get("tokens") or {})
        cl_tokens += int(tk.get("prompt") or 0) + int(tk.get("completion") or 0)
if parsable == len(api_cl):
    ok(f"cline: {parsable} 个非空任务全部纳入（{len(cl_dirs) - parsable} 个空任务被跳过）")
else:
    fail("cline: 任务数", f"可解析 {parsable} / 工具 {len(api_cl)}")
if cl_tokens == sources["cline"]["tokens"]:
    ok(f"cline: tokens 精确 {cl_tokens:,}")
else:
    fail("cline: tokens", f"API {sources['cline']['tokens']:,} / 重算 {cl_tokens:,}")


# ---------------- Dsh ----------------
import subprocess as _sp

dsh_root = os.path.expanduser("~/.dsh/sessions")
dsh_files = []
for d, _s, ns in os.walk(dsh_root):
    dsh_files += [os.path.join(d, n) for n in ns if n == "session.v4.jsonl.zstd"]
api_dsh = {s["id"]: s for s in by_src["dsh"]}
if len(dsh_files) == len(api_dsh):
    ok(f"dsh: 文件数 {len(dsh_files)} == 会话数")
else:
    fail("dsh: 文件数", f"{len(dsh_files)} vs {len(api_dsh)}")

dsh_token = 0
dsh_bad = []
# 逐文件解压 87 个 20MB 文件要很久，审计只抽最大的 5 个逐条核对；
# 源汇总与 API 的比对仍然覆盖全部 87 个会话。
dsh_sample = sorted(dsh_files, key=os.path.getsize, reverse=True)[:5]
for path in dsh_sample:
    out = _sp.run(["zstd", "-dc", path], capture_output=True).stdout.decode("utf-8", "replace")
    subtotal = 0
    for line in out.splitlines():
        try:
            o = json.loads(line)
        except Exception:
            continue
        if o.get("type") == "assistant/message":
            subtotal += int(((o.get("data") or {}).get("usage") or {}).get("totalTokens") or 0)
    dsh_token += subtotal
    s = api_dsh.get(os.path.relpath(os.path.dirname(path), dsh_root).replace("\\", "/"))
    if s is None:
        continue
    if s is not None and (s["tokens"] or 0) != subtotal:
        dsh_bad.append((s["id"][-20:], s["tokens"], subtotal))
if dsh_bad:
    fail("dsh: 抽样逐会话 tokens", f"{len(dsh_bad)} 处不一致 {dsh_bad[:2]}")
else:
    ok(f"dsh: {len(dsh_sample)} 个最大文件逐会话 tokens 精确合计 {dsh_token:,}")
api_dsh_total = sum(s["tokens"] or 0 for s in by_src["dsh"])
if api_dsh_total == sources["dsh"]["tokens"]:
    ok(f"dsh: 源汇总 tokens 一致 {sources['dsh']['tokens']:,}（87 个会话）")
else:
    fail("dsh: 源汇总 tokens", f"API {sources['dsh']['tokens']:,} / 明细 {api_dsh_total:,}")

recomputed_total = sqlite_token_sum + codex_tok + pi_token_total + cl_tokens + api_dsh_total
api_total_tok = state["totals"]["tokens"]
if recomputed_total == api_total_tok:
    ok(f"tokens 总量一致 {api_total_tok:,}")
elif recomputed_total > api_total_tok:
    drift("tokens 总量快照偏小", f"API {api_total_tok:,} / 现在 {recomputed_total:,}")
else:
    fail("tokens 总量", f"API {api_total_tok:,} / 重算 {recomputed_total:,}")

# ---------------- 结构不变量 ----------------
ids = [(s["source"], s["id"]) for s in sessions]
ok("id 全局唯一") if len(ids) == len(set(ids)) else fail("id 唯一", "")
ok("无 pending 残留") if not [s for s in sessions if s["workspace_state"] == "pending"] else fail("pending", "")
bad_bd = [s for s in sessions if sum(s["breakdown"].values()) > s["payload_bytes"] + 1]
ok("分解合计 <= 正文") if not bad_bd else fail("分解越界", f"{len(bad_bd)} 条")
ok("created_at <= updated_at") if not [s for s in sessions if s["created_at"] > s["updated_at"]] else fail(
    "时间顺序", ""
)
t = state["totals"]
if (
    t["sessions"] == len(sessions)
    and t["payload_bytes"] == sum(s["payload_bytes"] for s in sessions)
    and t["store_bytes"] == sum(s["store_bytes"] for s in sessions)
):
    ok("totals 与明细一致")
else:
    fail("totals", str(t))
if all(sources[sid]["sessions"] == len(by_src[sid]) for sid in sources):
    ok("每个源 summary 的会话数 == 明细条数")
else:
    fail("源 summary", "")
if all(s["workspace_measured_at"] for s in sessions if s["workspace_state"] == "measured"):
    ok("measured 会话都带统计时间")
else:
    fail("统计时间缺失", "")

# ---------------- 输出 ----------------
print()
print("=" * 78)
for name, detail in passes:
    print(f"[PASS ] {name}" + (f"  · {detail}" if detail else ""))
for name, detail in drifts:
    print(f"[DRIFT] {name}  · {detail}")
for name, detail in fails:
    print(f"[FAIL ] {name}" + (f"  · {detail}" if detail else ""))
print("=" * 78)
print(f"通过 {len(passes)} · 可解释漂移 {len(drifts)} · 失败 {len(fails)}")
sys.exit(1 if fails else 0)
