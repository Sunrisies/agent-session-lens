#!/bin/sh
echo "=== 清理旧隧道和 agent"
pkill -f '8388:127.0.0.1:7878' 2>/dev/null || true
pkill -f '/opt/agent-session-lens/agent-session-lens --agent' 2>/dev/null || true
sleep 1

echo "=== 建立反向隧道：本机服务端 7878 -> 树莓派 8388"
# 用 ssh -N -R 把"本机"的 7878 映射到树莓派的 8388
# 注意方向：这条命令要在本机执行，这里给出树莓派侧等待的端口
echo "需要在 Windows 本机执行："
echo "  ssh -N -R 8388:127.0.0.1:7878 -p 11001 root@sunrise1024.top"
