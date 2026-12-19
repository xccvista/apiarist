"""Run the isolated knowledge view / WebSocket round trip with a loopback provider."""
import json
import os
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import subprocess
import tempfile
import threading
import time

ROOT = Path(__file__).resolve().parents[1]
TEST = "ui::tests_knowledge_reader::live::live_knowledge_roundtrip"


class Provider(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        self.send_response(200)
        self.end_headers()
        self.wfile.write(b'{"data":[{"id":"fixture"}],"default_generation_settings":{"n_ctx":65536}}')

    def do_POST(self):
        request = json.loads(self.rfile.read(int(self.headers['Content-Length'])))
        self.send_response(200)
        if request.get('stream'):
            users = [m.get('content') for m in request.get('messages', []) if m.get('role') == 'user']
            if users:
                self.server.received.append(users[-1])
            self.send_header('Content-Type', 'text/event-stream')
            self.end_headers()
            self.wfile.write(b'data: {"choices":[{"index":0,"delta":{"content":"OK"},"finish_reason":null}]}\n\n'
                             b'data: {"choices":[{"index":0,"delta":{},"finish_reason":"stop"}]}\n\n'
                             b'data: [DONE]\n\n')
        else:
            self.end_headers()
            self.wfile.write(b'{"choices":[{"message":{"role":"assistant","content":"OK"},"finish_reason":"stop"}]}')


def exercise(base, port):
    data = base / 'data'
    config = base / 'config.toml'
    config.write_text(f'[[provider]]\nname="loopback"\nbase_url="http://127.0.0.1:{port}/v1"\n'
                      'models=["fixture"]\ndefault=true\ncontext_window=65536\n', encoding='utf8')
    (base / 'project').mkdir()
    env = dict(os.environ, APIARIST_DATA_DIR=str(data), APIARIST_CONFIG=str(config),
               APIARIST_LIVE_FIXTURE=str(base), NO_PROXY='127.0.0.1,localhost')
    cli = ROOT / 'target' / 'debug' / ('apiarist.exe' if os.name == 'nt' else 'apiarist')
    proc = subprocess.Popen([cli, 'serve'], cwd=base, env=env)
    try:
        deadline = time.monotonic() + 30
        while not (data / 'endpoint.json').exists():
            if proc.poll() is not None or time.monotonic() > deadline:
                raise RuntimeError('隔离内核未启动')
            time.sleep(0.05)
        out = subprocess.run(['cargo', 'test', '-p', 'apiarist-view', '--offline', '--',
                              TEST, '--exact', '--ignored', '--nocapture'], cwd=ROOT, env=env,
                             stdout=subprocess.PIPE, encoding='utf8')
        print(out.stdout)
        out.check_returncode()
        if '1 passed; 0 failed' not in out.stdout:
            raise RuntimeError('联调用例未执行')
    finally:
        if proc.poll() is None:
            try:
                subprocess.run([cli, 'rpc', 'kernel/shutdown', '{}'], cwd=base, env=env,
                               timeout=10, check=True, stdout=subprocess.DEVNULL)
                proc.wait(timeout=10)
            finally:
                if proc.poll() is None:
                    proc.kill()
                    proc.wait()


if __name__ == '__main__':
    subprocess.run(['cargo', 'build', '-p', 'apiarist-cli', '--offline'], cwd=ROOT, check=True)
    with tempfile.TemporaryDirectory() as folder, ThreadingHTTPServer(('127.0.0.1', 0), Provider) as server:
        server.received = []
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            exercise(Path(folder), server.server_port)
            expected = ['目标：开启前', '目标：保留原句', '目标：停止后']
            if server.received != expected:
                raise RuntimeError(f'回环服务实收消息不符，收到 {len(server.received)} 条')
            print('PASS: 3 条用户原话按序到达回环服务，无重复')
        finally:
            server.shutdown()
