#!/usr/bin/env bash
# 验证发布出来的真实产物（不是本地 debug 构建）
set -u
BASE="/mnt/c/Users/hover/AppData/Local/Temp/asl-verify"
cd "$BASE" || exit 1

echo "=========== 1. 各包里的二进制架构与 glibc 要求"
for f in agent-session-lens-v0.1.0-linux-*.tar.gz; do
  d="x-${f%.tar.gz}"
  rm -rf "$d"; mkdir -p "$d"; tar xzf "$f" -C "$d"
  bin="$d/agent-session-lens"
  echo "--- $f"
  file "$bin" | cut -c1-150
  echo -n "   需要的最高 GLIBC: "
  objdump -T "$bin" 2>/dev/null | grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -1
  echo -n "   动态库依赖: "
  objdump -p "$bin" 2>/dev/null | awk '/NEEDED/{printf "%s ", $2}'; echo
done

echo
echo "=========== 2. 在 Linux(x86_64) 上真跑发布版的 linux-x64"
cd "x-agent-session-lens-v0.1.0-linux-x64" || exit 1
ls -lh agent-session-lens | awk '{print "   体积:", $5}'
./agent-session-lens --serve --no-open --port 7940 > /tmp/asl-rel.log 2>&1 &
PID=$!
sleep 7
echo -n "   health: "; curl -s --max-time 5 http://127.0.0.1:7940/api/health; echo
echo -n "   首页:   "; curl -s -o /dev/null -w '%{http_code} %{size_download} bytes\n' http://127.0.0.1:7940/
echo -n "   静态资源: "; curl -s http://127.0.0.1:7940/ | grep -o 'assets/[^"]*' | tr '\n' ' '; echo
echo -n "   9 个源: "
curl -s --max-time 40 http://127.0.0.1:7940/api/state > /tmp/asl-rel-state.json
python3 - <<'PY'
import json
d = json.load(open('/tmp/asl-rel-state.json'))
print(len(d["sources"]), "sources |", ", ".join(f'{s["id"]}:{s["status"]}' for s in d["sources"]))
PY
echo -n "   --once 是否可跑: "
./agent-session-lens --once 2>/dev/null | head -c 60; echo
echo -n "   autostart 机制: "
curl -s http://127.0.0.1:7940/api/autostart; echo
kill $PID 2>/dev/null
sleep 1
echo "   进程日志:"; tail -3 /tmp/asl-rel.log | sed 's/^/     /'
