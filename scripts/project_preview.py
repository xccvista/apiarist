"""Local-only smoke for project preview. Uses a synthetic project and an empty data root."""
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

EXE = Path(__file__).resolve().parents[1] / "target/debug" / (
    "apiarist.exe" if os.name == "nt" else "apiarist"
)


def snapshot(root):
    return {p.relative_to(root): p.read_bytes() if p.is_file() else None
            for p in root.rglob("*")}


def check():
    with TemporaryDirectory() as tmp:
        base = Path(tmp)
        root = base / "project"
        git = root / ".git"
        git.mkdir(parents=True)
        (git / "config").write_bytes(b"\xff")
        (root / "test").write_bytes(b"\xff")
        (root / "doc").write_bytes(b"private\ntext")
        (root / "code").write_bytes(b"raise Exception('never execute')")
        before = snapshot(root)
        data = base / "data"
        env = dict(os.environ, APIARIST_DATA_DIR=str(data),
                   APIARIST_CONFIG=str(base / "absent.toml"))

        def run(*files, choice="", directory=root, success=True):
            proc = subprocess.run(
                [EXE, "project", "preview", "--root", directory, *files],
                input=choice, text=True, encoding="utf-8", capture_output=True,
                env=env, cwd=base, timeout=15,
            )
            assert (proc.returncode == 0) == success, (files, proc.stderr)
            assert "private" not in proc.stdout + proc.stderr
            return proc.stdout

        def change_before_choice(new_bytes):
            proc = subprocess.Popen(
                [EXE, "project", "preview", "--root", str(root), "doc"],
                stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                stderr=subprocess.PIPE, text=True, encoding="utf-8",
                env=env, cwd=base,
            )
            seen = []
            for line in proc.stdout:
                seen.append(line)
                if "输入要复核的编号" in line:
                    break
            assert '1 "doc"' in "".join(seen), seen
            (root / "doc").write_bytes(new_bytes)
            out, err = proc.communicate("1\n", timeout=15)
            return proc.returncode, "".join(seen) + out, err

        output = run("doc", "code", choice="1\n")
        assert '1 "doc"' in output and '2 "code"' in output
        assert '复核一致 "doc"' in output and output.count("复核一致") == 1
        for choice in ("", "\n"):
            assert "已跳过" in run("doc", choice=choice)
        assert snapshot(root) == before
        run(".git/config", success=False)
        run("config", directory=git, success=False)
        (root / "doc").write_bytes(b"new")
        assert "3 字节" in run("doc")
        code, out, err = change_before_choice(b"old")
        assert code != 0 and "来源已变化" in err and "复核一致" not in out, (code, out, err)
        external = base / "outside"
        external.mkdir()
        (external / "doc").write_bytes(b"other")
        link = root / "link"
        if os.name == "nt":
            subprocess.run(["powershell.exe", "-NoProfile", "-Command",
                            "New-Item -ItemType Junction -Path link -Target ../outside -ErrorAction Stop | Out-Null"],
                           cwd=root, check=True)
        else:
            link.symlink_to(external, target_is_directory=True)
        run("link/doc", success=False)
        assert not data.exists() and not (base / "absent.toml").exists()
        print("PASS preview, subset, skip, EOF, reopen, Git, linked directory, same-length reject, isolated data")


if __name__ == "__main__":
    check()
