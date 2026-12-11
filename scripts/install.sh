#!/bin/sh
# Agent 会话总览 —— Linux 一键安装脚本（树莓派 / 普通服务器通用）
#
#   curl -fsSL https://raw.githubusercontent.com/Sunrisies/agent-session-lens/main/scripts/install.sh | sh
#   sh install.sh --service          # 顺带装成 systemd 服务并启动
#   sh install.sh --version=v0.1.2   # 指定版本（默认取最新的 Release）
#
# 默认优先安装 musl 静态构建：完全不依赖 glibc 版本，任何 Linux 都能跑。
set -eu

REPO="Sunrisies/agent-session-lens"
PREFIX="${ASL_PREFIX:-/opt/agent-session-lens}"
VERSION=""
WITH_SERVICE=0

for arg in "$@"; do
  case "$arg" in
    --service) WITH_SERVICE=1 ;;
    --version=*) VERSION="${arg#*=}" ;;
    --prefix=*) PREFIX="${arg#*=}" ;;
    -h|--help)
      sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *) echo "未知参数: $arg" >&2; exit 2 ;;
  esac
done

need() {
  command -v "$1" >/dev/null 2>&1 || { echo "缺少命令: $1" >&2; exit 1; }
}
need uname
need tar
if command -v curl >/dev/null 2>&1; then
  FETCH="curl -fsSL"
elif command -v wget >/dev/null 2>&1; then
  FETCH="wget -qO-"
else
  echo "需要 curl 或 wget" >&2
  exit 1
fi

# ---- 选架构：优先 musl 静态版 ----
machine="$(uname -m)"
case "$machine" in
  aarch64|arm64)   ASSET="linux-arm64-musl" ;;
  armv7l|armv6l)   ASSET="linux-armv7-musl" ;;
  x86_64|amd64)    ASSET="linux-x64-musl" ;;
  *) echo "不支持的架构: $machine" >&2; exit 1 ;;
esac

# ---- 解析版本 ----
# 依次尝试：releases/latest 的重定向 → GitHub API → 报错提示手动指定。
# 之所以优先用重定向，是因为匿名调 api.github.com 很容易被 403 限流。
latest_via_redirect() {
  if command -v curl >/dev/null 2>&1; then
    url=$(curl -fsSLI -o /dev/null -w "%{url_effective}" \
      "https://github.com/${REPO}/releases/latest" 2>/dev/null || true)
  else
    url=$(wget --spider -S "https://github.com/${REPO}/releases/latest" 2>&1 \
      | tr -d "\r" | awk "/^ *[Ll]ocation:/{print \$2}" | tail -1)
  fi
  case "$url" in
    */tag/*) printf "%s" "${url##*/tag/}" ;;
  esac
}

latest_via_api() {
  $FETCH "https://api.github.com/repos/${REPO}/releases/latest" 2>/dev/null \
    | grep -o '"tag_name"[^,]*' | head -1 | cut -d'"' -f4
}

if [ -z "$VERSION" ]; then
  VERSION="$(latest_via_redirect)"
  [ -n "$VERSION" ] || VERSION="$(latest_via_api)"
  [ -n "$VERSION" ] || {
    echo "无法自动获取最新版本号，请用 --version=vX.Y.Z 指定" >&2
    exit 1
  }
fi

URL="https://github.com/${REPO}/releases/download/${VERSION}/agent-session-lens-${VERSION}-${ASSET}.tar.gz"
echo "架构: ${machine} → ${ASSET}"
echo "版本: ${VERSION}"
echo "下载: ${URL}"

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
$FETCH "$URL" > "$TMP/asl.tar.gz"

mkdir -p "$PREFIX"
tar xzf "$TMP/asl.tar.gz" -C "$PREFIX"
chmod +x "$PREFIX/agent-session-lens"

echo
echo "已安装: $PREFIX/agent-session-lens"
if command -v file >/dev/null 2>&1; then
  echo "  架构: $(file "$PREFIX/agent-session-lens" | cut -d, -f1-2)"
fi
# 静态构建的产物不会列出 NEEDED 依赖
if command -v objdump >/dev/null 2>&1; then
  deps="$(objdump -p "$PREFIX/agent-session-lens" 2>/dev/null | awk '/NEEDED/{printf "%s ", $2}')"
  if [ -z "$deps" ]; then echo "  动态依赖: 无（静态链接）"; else echo "  动态依赖: $deps"; fi
fi

# ---- 可选：systemd 服务 ----
if [ "$WITH_SERVICE" = "1" ]; then
  if [ "$(id -u)" != "0" ] || ! command -v systemctl >/dev/null 2>&1; then
    echo "跳过 systemd：需要 root 且有 systemctl" >&2
  else
    cat > /etc/systemd/system/agent-session-lens.service <<UNIT
[Unit]
Description=Agent Session Lens (local read-only session overview)
After=network-online.target

[Service]
Type=simple
ExecStart=${PREFIX}/agent-session-lens --serve --no-open
Restart=on-failure
RestartSec=5

[Install]
WantedBy=multi-user.target
UNIT
    systemctl daemon-reload
    systemctl enable --now agent-session-lens
    sleep 2
    echo
    echo "systemd 服务已启动:"
    systemctl --no-pager --lines=3 status agent-session-lens || true
  fi
fi

cat <<TIP

服务只监听 127.0.0.1，远程查看请用 SSH 隧道：

  ssh -N -L 7878:127.0.0.1:7878 -p <端口> <用户>@<主机>
  然后本地浏览器打开 http://127.0.0.1:7878/

手动前台运行：
  ${PREFIX}/agent-session-lens --serve --no-open --port 7878

只想扫一次、输出 JSON：
  ${PREFIX}/agent-session-lens --once

注意：本机如果没有安装任何被支持的 agent，界面会显示 9 个源全部「未发现」，这是正常的。
TIP
