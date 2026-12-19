"""Replay the existing project registration path in a disposable kernel, without a model."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
CLI = ROOT / "target" / "debug" / ("apiarist.exe" if os.name == "nt" else "apiarist")


def snapshot(root):
    return {p.relative_to(root).as_posix(): hashlib.sha256(p.read_bytes()).hexdigest()
            if p.is_file() else "directory" for p in root.rglob("*")}


def check(condition, message):
    if not condition:
        raise RuntimeError(message)


def exercise(base, rpc, case):
    folder = base / case
    folder.mkdir()
    fixtures = {"README.md": "# Fixture", "example.py": "answer = 42",
                "test_example.py": "from example import answer\nassert answer == 42"}
    for name, content in fixtures.items():
        (folder / name).write_text(content, encoding="utf8")
    meta = folder / ".apiarist"
    if case == "orphan":
        meta.mkdir()
        (meta / "project.json.bak").write_bytes(b"older")
    elif case == "existing":
        meta.mkdir()
        (meta / "project.json").write_bytes(b'{"id":"previous"}')
        (meta / "project.json.bak").write_bytes(b"older")
    elif case == "blocked":
        meta.write_bytes(b"unrelated file")

    before = snapshot(folder)
    initial = rpc("project/list")
    check(snapshot(folder) == before, "list changed fixture")
    if case in ("existing", "orphan"):
        for method, params in (("project/create", {"name": case}),
                               ("project/rebind-dir", {"projectId": initial["activeProjectId"]})):
            try:
                rpc(method, rootDir=str(folder), **params)
            except subprocess.CalledProcessError as error:
                check("项目目录冲突" in error.stderr.decode("utf8"), "wrong rejection")
            else:
                raise RuntimeError("unexpected acceptance: " + method)
            check(snapshot(folder) == before, "conflict changed fixture")
            check(rpc("project/list") == initial, "project changed despite conflict")
        print(case, "create and rebind refused, files and projects unchanged")
        return
    result = rpc("project/create", name=case, rootDir=str(folder))
    pid = result["project"]["id"]
    after = snapshot(folder)
    registered = rpc("project/list")
    previous = {row["id"] for row in initial["projects"]}
    current = {row["id"] for row in registered["projects"]}
    check(pid not in previous and current == previous | {pid}, "registration mismatch")
    check(initial["activeProjectId"] == registered["activeProjectId"], "unexpected selection")
    check(bool(result["warn"]) == (case == "blocked"), "unexpected warning")
    changed = sorted(k for k in before if before[k] != after.get(k))
    added = sorted(after.keys() - before.keys())
    check(not changed, "unexpected changes")
    if case == "plain":
        check(json.loads((meta / "project.json").read_bytes())["id"] == pid, "metadata mismatch")
    check(all(k.startswith(".apiarist/") or k == ".apiarist" for k in added), "outside scaffold")
    check(bool(added) == (case != "blocked"), "unexpected scaffold")
    if case == "plain":
        check(rpc("project/scaffold", projectId=pid)["wroteProjectJson"] is False, "not idempotent")
    rpc("project/select", projectId=pid)
    check(rpc("project/list")["activeProjectId"] == pid, "selection mismatch")
    check(rpc("knowledge/spec/list", projectId=pid)["specs"] == [], "unexpected Spec")
    page = rpc("knowledge/reader/get", projectId=pid, request={"action": "current"})
    check(page["projectId"] == pid and page["page"]["state"] == "empty", "unexpected current")
    check(snapshot(folder) == after, "selection or readback changed fixture")
    print(case, "added", len(added), "changed", changed, "warn", bool(result["warn"]),
          "registered and selected, no Spec, empty current")


def run(base):
    data = base / "data"
    config = base / "config.toml"
    config.write_text('[[provider]]\nname="fixture"\nbase_url="http://127.0.0.1:1/v1"\n'
                      'models=["fixture"]\ndefault=true\ncontext_window=65536\n', encoding="utf8")
    env = dict(os.environ, APIARIST_CONFIG=str(config), APIARIST_DATA_DIR=str(data),
               NO_PROXY="localhost,127.0.0.1")

    def rpc(method, **params):
        raw = subprocess.check_output([CLI, "rpc", method, json.dumps(params)],
                                      cwd=base, env=env, stderr=subprocess.PIPE, timeout=30)
        return json.loads(raw)

    proc = subprocess.Popen([CLI, "serve"], cwd=base, env=env, stdout=subprocess.DEVNULL)
    try:
        deadline = time.monotonic() + 30
        while not (data / "endpoint.json").exists():
            check(proc.poll() is None and time.monotonic() < deadline, "kernel unavailable")
            time.sleep(0.05)
        for case in ("plain", "existing", "orphan", "blocked"):
            exercise(base, rpc, case)
        occupied = base / "cli-warning"
        occupied.mkdir()
        (occupied / ".apiarist").write_bytes(b"occupied")
        result = subprocess.run([CLI, "project", "new", "cli-warning", "--root", occupied],
                                cwd=base, env=env, capture_output=True, timeout=30, check=True)
        check("项目已登记，请勿重复登记" in result.stderr.decode("utf8"), "missing CLI warning")
        print("CLI warning confirmed")
    finally:
        if proc.poll() is None:
            try:
                if (data / "endpoint.json").exists():
                    rpc("kernel/shutdown")
                    proc.wait(timeout=10)
            finally:
                if proc.poll() is None:
                    proc.kill()
                    proc.wait()


if __name__ == "__main__":
    subprocess.run(["cargo", "build", "--offline", "-p", "apiarist-cli"], cwd=ROOT, check=True)
    with tempfile.TemporaryDirectory() as folder:
        run(Path(folder))
