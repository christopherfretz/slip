"""Compare the WP-457 argument cut and unmodified LLVM 19 MD5.cpp."""
import argparse
import json
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from wp456.replay import check, run


CASES = {
    "Argument": ((135, 77, 3, 107), (211, 1, 2, 79), "verified", 0),
    "MD5": ((108, 276, 2, 102), (108, 276, 2, 102), "verified_by_outcome", 27),
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for field in ["llvm", "database", "control", "probe", "output"]:
        parser.add_argument(field, type=Path)
    parser.add_argument("--case", choices=CASES, action="append")
    args = parser.parse_args()
    args.llvm = args.llvm.resolve()
    for case in args.case or CASES:
        pair = []
        caller = HERE / "argument.cpp" if case == "Argument" else None
        for label, binary in [("control", args.control), ("probe", args.probe)]:
            folder = args.output.resolve() / case / label
            run(args, case, folder, binary.resolve(), caller, "stay llvm::finish\nstay llvm::MemoryBuffer\n")
            pair.append(check(folder, case, label == "probe", CASES))
            summary = json.loads((folder / "summary.json").read_bytes())
            retries = [r["lookup_retries"] for r in summary["rounds"]]
            if caller and label == "probe":
                assert retries == [1, 0]
                assert "LLVM_LIKELY(::mason::support::endian::read32le(" in (folder / "patch").read_text()
            else:
                assert not any(retries)
        control, probe = pair
        assert not control - probe
        assert len(probe - control) == (76 if caller else 0)
        print(case, len(control), len(probe), CASES[case][2], flush=True)


if __name__ == "__main__":
    main()
