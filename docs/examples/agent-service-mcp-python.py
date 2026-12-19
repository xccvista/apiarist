#!/usr/bin/env python3
"""apiarist 对外 Agent 服务的最小 MCP stdio 客户端示例（仅标准库）。

用途：
    以子进程启动 `apiarist mcp serve --config <策略 toml>`，完成 MCP stdio 握手
    （initialize -> notifications/initialized），随后列出工具、调用
    apiarist_capabilities 打印授权信封，并可选调用 apiarist_project_list 打印项目数。

用法：
    python agent-service-mcp-python.py --apiarist <apiarist 可执行文件路径> --config <仓库外策略 toml 路径> [--list-tools]

最小运行例子（需先启动内核：apiarist serve）：
    python agent-service-mcp-python.py --apiarist apiarist --config C:/path/outside/repo/agent-service.toml --list-tools
"""
import argparse
import json
import queue
import subprocess
import sys
import threading

TIMEOUT = 60.0  # 单行读取超时（秒）


def fail(msg):
    print(f"错误：{msg}", file=sys.stderr)
    sys.exit(1)


class McpStdioClient:
    """MCP stdio 客户端：每行一个 JSON-RPC 2.0 消息，UTF-8、\\n 结尾。"""

    def __init__(self, apiarist, config):
        try:
            self.proc = subprocess.Popen(
                [apiarist, "mcp", "serve", "--config", config],
                stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=None,
                text=True, encoding="utf-8", bufsize=1)
        except (OSError, ValueError) as exc:
            fail(f"启动 apiarist 失败：{exc}")
        self._lines = queue.Queue()
        threading.Thread(target=self._read_loop, daemon=True).start()

    def _read_loop(self):
        for line in self.proc.stdout:
            self._lines.put(line)
        self._lines.put(None)  # EOF 标记

    def send(self, msg):
        try:
            self.proc.stdin.write(json.dumps(msg, ensure_ascii=False) + "\n")
            self.proc.stdin.flush()
        except OSError as exc:
            fail(f"写入服务进程失败：{exc}")

    def request(self, method, params, req_id):
        self.send({"jsonrpc": "2.0", "id": req_id, "method": method, "params": params})
        while True:
            try:
                line = self._lines.get(timeout=TIMEOUT)
            except queue.Empty:
                fail(f"等待 {method} 响应超时（{TIMEOUT:.0f} 秒）")
            if line is None:
                fail(f"服务进程提前退出，未收到 {method} 响应")
            line = line.strip()
            if not line:
                continue
            try:
                msg = json.loads(line)
            except json.JSONDecodeError:
                fail(f"收到非 JSON 行：{line[:200]}")
            if msg.get("id") != req_id:
                continue  # 跳过通知及其他消息
            if "error" in msg:
                fail(f"{method} 返回错误：{msg['error']}")
            return msg.get("result") or {}

    def notify(self, method):
        self.send({"jsonrpc": "2.0", "method": method})

    def close(self):
        try:
            if self.proc.stdin and not self.proc.stdin.closed:
                self.proc.stdin.close()
        except OSError:
            pass
        if self.proc.poll() is None:
            self.proc.terminate()
        try:
            self.proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.proc.kill()


def parse_envelope(call_result, tool):
    """从 result.content（数组且首项 text 为 JSON 字符串）解析 JSON 信封。"""
    content = call_result.get("content")
    if isinstance(content, list) and content and isinstance(content[0], dict):
        text = content[0].get("text")
        if isinstance(text, str):
            try:
                env = json.loads(text)
                if isinstance(env, dict):
                    return env
            except json.JSONDecodeError:
                pass
    fail(f"无法解析 {tool} 的 result.content JSON 信封")
    return {}


def main():
    parser = argparse.ArgumentParser(description="apiarist MCP stdio 最小客户端示例")
    parser.add_argument("--apiarist", default="apiarist", help="apiarist 可执行文件路径（默认 apiarist）")
    parser.add_argument("--config", required=True, help="仓库外策略 toml 路径（必填）")
    parser.add_argument("--list-tools", action="store_true", help="额外调用 apiarist_project_list 打印项目数")
    args = parser.parse_args()
    client = McpStdioClient(args.apiarist, args.config)
    try:
        # 1) initialize（id=1）
        init = client.request("initialize", {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "apiarist-mcp-python-example", "version": "0.1.0"}}, 1)
        print(f"initialize 成功：serverInfo={init.get('serverInfo')}")
        # 2) notifications/initialized（无 id，不等待响应）
        client.notify("notifications/initialized")
        # 3) tools/list（id=2）
        tools = client.request("tools/list", {}, 2).get("tools") or []
        print(f"工具数量：{len(tools)}")
        for tool in tools:
            print(f"  - {tool.get('name')}")
        # 4) tools/call apiarist_capabilities（id=3）
        env = parse_envelope(
            client.request("tools/call", {"name": "apiarist_capabilities", "arguments": {}}, 3),
            "apiarist_capabilities")
        if env.get("ok") is not True:
            fail(f"apiarist_capabilities 返回失败：{env.get('error')}")
        result, policy = env.get("result") or {}, (env.get("result") or {}).get("policy") or {}
        print(f"ok: {env.get('ok')}")
        print(f"callerId: {result.get('callerId')}")
        print(f"allowedProjects: {policy.get('allowedProjects')}")
        print(f"serviceVersion: {result.get('serviceVersion')}")
        print(f"taskVisibility: {policy.get('taskVisibility')}")
        # 5) --list-tools：额外调用 apiarist_project_list（id=4）
        if args.list_tools:
            penv = parse_envelope(
                client.request("tools/call", {"name": "apiarist_project_list", "arguments": {}}, 4),
                "apiarist_project_list")
            if penv.get("ok") is not True:
                fail(f"apiarist_project_list 返回失败：{penv.get('error')}")
            projects = (penv.get("result") or {}).get("projects") or []
            print(f"项目数：{len(projects)}")
    finally:
        client.close()


if __name__ == "__main__":
    main()
