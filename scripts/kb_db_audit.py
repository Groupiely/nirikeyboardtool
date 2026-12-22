#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""
QC Audit, Free KB/Mouse Dataset Prototype, and 100-Case Torture Test for nirikeyboardtool.
Run with: uv run scripts/kb_db_audit.py
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BIN = ROOT / "target" / "release" / "nirikeyboardtool"
LAYOUTS_JSON = ROOT / "assets" / "layouts.json"

UNIT_MAP = {
    None: 1.0,
    "u125": 1.25,
    "u15": 1.5,
    "mod": 1.5,
    "u175": 1.75,
    "u2": 2.0,
    "wide": 2.0,
    "u225": 2.25,
    "u625": 6.25,
    "space": 6.25,
}


def audit_layouts_json() -> None:
    data = json.loads(LAYOUTS_JSON.read_text())
    kb_ids = set()
    for kb in data["keyboards"]:
        assert kb["id"] not in kb_ids, f"Duplicate KB id: {kb['id']}"
        kb_ids.add(kb["id"])
        row_sums = [sum(UNIT_MAP[k.get("w")] for k in row) for row in kb["rows"]]
        # Verify 68-key and 84-key have exact 16.0u rectangular alignment
        if kb["id"] in ("68-key-65pct-ansi", "69-key-65pct-iso", "84-key-75pct-ansi"):
            assert all(abs(s - 16.0) < 1e-6 for s in row_sums), (
                f"{kb['id']} row width mismatch: {row_sums}"
            )
    mouse_ids = {m["id"] for m in data["mice"]}
    assert len(mouse_ids) == len(data["mice"]), "Duplicate mouse id"
    print(f"[PASS] layouts.json audit: {len(kb_ids)} keyboards, {len(mouse_ids)} mice")


def run_cli(cfg_dir: Path) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [str(BIN), "--organize-only", "--config-dir", str(cfg_dir)],
        check=False,
        capture_output=True,
        text=True,
        timeout=10,
    )


def snapshot_tree(root: Path) -> dict[str, bytes]:
    snap: dict[str, bytes] = {}
    for p in sorted(root.rglob("*")):
        if p.is_file() and not p.is_symlink():
            snap[str(p.relative_to(root))] = p.read_bytes()
    return snap


def runtime_run_dir() -> Path:
    xdg = os.environ.get("XDG_RUNTIME_DIR")
    if xdg:
        return Path(xdg) / "nirikeyboardtool-run"
    return Path.home() / ".cache" / "nirikeyboardtool" / "nirikeyboardtool-run"


def run_torture_cases(count: int = 100) -> None:
    assert BIN.exists(), f"Missing release binary at {BIN}"
    run_dir = runtime_run_dir()
    before_tmp = set(Path(tempfile.gettempdir()).glob("nirikeyboardtool-*"))
    before_run = set(run_dir.glob("stage-*")) if run_dir.exists() else set()

    passed = 0
    for i in range(count):
        with tempfile.TemporaryDirectory(prefix=f"nkt-qc-{i}-") as tmp:
            cfg = Path(tmp)
            case = i % 10

            if case == 0:
                # Missing config.kdl -> must fail cleanly, create nothing
                res = run_cli(cfg)
                assert res.returncode != 0
                assert list(cfg.iterdir()) == []
            elif case == 1:
                # Malformed KDL -> must fail, leave original untouched
                orig = "binds { Mod+T { broken "
                (cfg / "config.kdl").write_text(orig)
                res = run_cli(cfg)
                assert res.returncode != 0
                assert (cfg / "config.kdl").read_text() == orig
                assert not (cfg / "WIP-KB.kdl").exists()
            elif case == 2:
                # Invalid Niri action -> niri validate rejects, WIP-KB.kdl NOT written
                orig = 'binds { Mod+T { totally-fake-niri-action; } }\n'
                (cfg / "config.kdl").write_text(orig)
                res = run_cli(cfg)
                assert res.returncode != 0
                assert (cfg / "config.kdl").read_text() == orig
                assert not (cfg / "WIP-KB.kdl").exists()
            elif case == 3:
                # Circular include loop -> must terminate fast, fail niri validate, and NOT write WIP-KB.kdl
                (cfg / "config.kdl").write_text('include "b.kdl"\nbinds {\n    Mod+T { close-window; }\n}\n')
                (cfg / "b.kdl").write_text('include "config.kdl"\nbinds {\n    Mod+Q { quit; }\n}\n')
                res = run_cli(cfg)
                assert res.returncode != 0
                assert "recursive include" in res.stderr
                assert not (cfg / "WIP-KB.kdl").exists()
            elif case == 4:
                # Missing required include -> must fail without writing WIP-KB.kdl
                (cfg / "config.kdl").write_text('include "does-not-exist.kdl"\n')
                res = run_cli(cfg)
                assert res.returncode != 0
                assert not (cfg / "WIP-KB.kdl").exists()
            elif case == 5:
                # Optional missing include -> must succeed
                (cfg / "config.kdl").write_text(
                    'include optional=true "missing-opt.kdl"\nbinds {\n    Mod+T { close-window; }\n}\n'
                )
                res = run_cli(cfg)
                assert res.returncode == 0, res.stderr
            elif case == 6:
                # Symlink loop inside config dir -> must not infinite-loop
                (cfg / "config.kdl").write_text('binds {\n    Mod+T { close-window; }\n}\n')
                os.symlink(cfg, cfg / "loop_link")
                res = run_cli(cfg)
                assert res.returncode == 0, res.stderr
            elif case == 7:
                # Existing niri-backup & tool-backup -> must be ignored (no recursive nesting)
                (cfg / "config.kdl").write_text('binds {\n    Mod+T { close-window; }\n}\n')
                (cfg / "niri-backup" / "old").mkdir(parents=True)
                (cfg / "niri-backup" / "old" / "config.kdl").write_text(
                    'binds { Mod+X { invalid-old-bind; } }\n'
                )
                (cfg / "tool-backup" / "old").mkdir(parents=True)
                (cfg / "tool-backup" / "old" / "config.kdl").write_text(
                    'binds { Mod+Y { invalid-old-bind; } }\n'
                )
                res = run_cli(cfg)
                assert res.returncode == 0, res.stderr
            elif case == 8:
                # KDL v1 syntax (true/false/null without #) -> must parse & validate
                (cfg / "config.kdl").write_text(
                    'binds {\n  Mod+Q hotkey-overlay-title=null { quit; }\n  Mod+WheelScrollDown { focus-workspace-down; }\n}\n'
                )
                res = run_cli(cfg)
                assert res.returncode == 0, res.stderr
                assert (cfg / "KEYBIND-GUIDE.md").exists()
            elif case == 9:
                # Subdir custom include + safety flags + action props + numeric spawn arg + valid WIP-KB.kdl
                sub = cfg / "custom"
                sub.mkdir()
                (sub / "laptop.kdl").write_text('binds {\n    Mod+Escape { toggle-keyboard-shortcuts-inhibit; }\n}\n')
                (cfg / "config.kdl").write_text(
                    'include "custom/laptop.kdl"\n'
                    'binds {\n'
                    '    Mod+Return { spawn "notify-send" "123"; }\n'
                    '    Mod+L allow-when-locked=true { spawn "swaylock"; }\n'
                    '    Mod+Shift+E { quit skip-confirmation=true; }\n'
                    '}\n'
                )
                before = snapshot_tree(cfg)
                res = run_cli(cfg)
                assert res.returncode == 0, res.stderr
                wip = (cfg / "WIP-KB.kdl").read_text()
                assert "allow-inhibiting=false" in wip
                assert "repeat=false" in wip
                assert 'spawn "notify-send" "123"' in wip
                assert "allow-when-locked=true" in wip
                assert "quit skip-confirmation=true" in wip
                # Original files in snapshot must remain identical
                for k, v in before.items():
                    assert (cfg / k).read_bytes() == v

            passed += 1

    after_tmp = set(Path(tempfile.gettempdir()).glob("nirikeyboardtool-*"))
    after_run = set(run_dir.glob("stage-*")) if run_dir.exists() else set()
    leaked = (after_tmp - before_tmp) | (after_run - before_run)
    assert not leaked, f"Leaked staging dirs: {leaked}"
    print(f"[PASS] {passed}/{count} torture-test simulations passed with 0 staging/tmp leaks!")


def main() -> int:
    count = 100
    if len(sys.argv) == 3 and sys.argv[1] == "--count":
        count = max(1, min(10_000, int(sys.argv[2])))
    audit_layouts_json()
    run_torture_cases(count)
    return 0


if __name__ == "__main__":
    sys.exit(main())
