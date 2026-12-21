"""WP-528. Run python3 probes/central_type_pin.py PATH_TO_SLIP EMPTY_DIRECTORY.

A pin on a directive keeps both visible declarations. One is T, so the
operator left on the moving side ceases to participate in lookup in three
other commands. Use a hidden friend to keep the operator with T in the twin.
"""
import json
import os
from pathlib import Path
import subprocess
import sys


def run(root, friend):
    op = "bool operator==(T,T){return true;}"
    decl = "struct T {" + ("friend " + op if friend else "") + "};"
    src = root / "src"
    (src / "dep").mkdir(parents=True)
    files = {
        "central.h": "namespace old { " + decl + " }\n",
        "common.h": '#include "central.h"\nnamespace old { inline int moving(){return 4;} }\n'
                    "using namespace old;\nnamespace old { inline int spare(){return 5;} }\n",
        "dep/anchor.h": "namespace old { int anchor(); }\n",
        "m.cpp": '#include "common.h"\nint m(){return moving();}\n',
        "b.cpp": '#include "common.h"\nint b(){return moving();}\n',
        "c.cpp": '#include "dep/anchor.h"\nnamespace acme {int pick(int);}\nint pick(int);\n'
                 '#include "common.h"\nint c(){return pick(1);}\n',
        "check.h": '#include "central.h"\n'
                   + ("" if friend else "namespace old { inline " + op + " }\n")
                   + "inline bool same(old::T a) {return a==a;}\n",
    }
    for i in range(3):
        files[f"check{i}.cpp"] = f'#include "check.h"\nint read{i}(old::T a){{return same(a);}}\n'
    for name, text in files.items():
        (src / name).write_text(text)
    db = root / "compile_commands.json"
    db.write_text(json.dumps([
        dict(directory=str(src), file=str(src / f),
             arguments=["clang++", "-std=c++20", "-c", str(src / f)])
        for f in files if f.endswith(".cpp")
    ]))
    summary = root / "summary.json"
    subprocess.run([
        sys.argv[1], "migrate", "run", "--from", "old", "--to", "acme",
        "-j", "1", "--judge-rounds", "18", "--db", db, "--owned", src,
        "--readonly", src / "dep", "--store", root / "store", "--summary", summary,
        "--relative-to", src, "--patch", root / "final.patch", "--rounds-dir", root / "rounds",
        "--site-ladders", "--no-namespace-anchors",
    ], check=True, env={**os.environ, "SLIP_HARNESS": "1", "TMPDIR": str(root)})
    result = json.loads(summary.read_text())
    ladder = result["rounds"][0]["site_ladders"]
    pins = [e for e in ladder["elements"] if e["kind"] == "hard_pin"]
    print(root.name, result["stop_reason"], ladder["judge_rounds"],
          [(e["id"], len(e["keys"]), e["harmed"], e["state"]) for e in pins])
    if friend:
        assert result["stop_reason"] == "refusal_free" and ladder["judge_rounds"] == 4
        assert len(pins) == 1 and pins[0]["harmed"] == 0
    else:
        assert result["stop_reason"] == "verify_rejected" and ladder["judge_rounds"] == 18
        assert len(pins) == 4 and all(e["state"] == "deferred" for e in pins)
        assert all(len(e["keys"]) == 2 and e["harmed"] == 3 for e in pins)
        assert len({tuple(e["keys"]) for e in pins}) == 1
        assert len({tuple(e["harmed_readers"]) for e in pins}) == 1
        for e in pins:
            assert any(f["kind"] == "forwarder" and f["birth_context"] == [e["id"]]
                       and f["state"] == "reverted" for f in ladder["elements"])


if __name__ == "__main__":
    for hidden in (False, True):
        run(Path(sys.argv[2]).resolve() / ("friend" if hidden else "separate"), hidden)
