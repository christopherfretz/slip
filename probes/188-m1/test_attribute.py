#!/usr/bin/env python3
"""Small kept-run replay with an edited header shared by rejected observers."""

import argparse
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from attribute import Geometry, Paths, Range, attribute, forced_records


def write(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value), encoding="utf-8")
    return path


class Attribution(unittest.TestCase):
    def test_accepted_edts_reports(self):
        with tempfile.TemporaryDirectory() as directory:
            run = Path(directory)
            edits, plan = "a" * 64, "b" * 64
            kept = run / "migrate-store/edits" / f"{edits}.edts"
            kept.parent.mkdir(parents=True)
            kept.touch()
            row = {"round": 1, "edit_set_id": edits, "edit_set_state": "accepted"}
            document = {"kind": "EDTS", "sections": {"set": {
                "state": "accepted", "round": 1, "plan": plan,
                "files": [{"path": "/source/Shared.h"}],
                "reports": [{"report": {
                    "message": "probe m1 f4.divergent", "attached": False,
                    "place": {"file": 0, "lo": 20, "hi": 26},
                }}],
            }}}
            args = argparse.Namespace(run=run, slip="slip")
            with patch("attribute.dump", return_value=document) as read:
                records, source = forced_records(args, {"plan": plan}, row, [run / "migrate-store"])
                read.assert_called_once_with("slip", kept)
            self.assertEqual(source, "accepted_edts")
            self.assertEqual(records, [{"path": "/source/Shared.h", "lo": 20, "hi": 26,
                                        "class": "probe m1 f4.divergent"}])

    def test_kept_run(self):
        with tempfile.TemporaryDirectory() as directory:
            self.check_kept_run(Path(directory))

    def check_kept_run(self, run):
        path = "/checkout/llvm/include/Shared.h"
        pre = b"int call() { return llvm::f(); }\n"
        prefix = b"// moved namespace\n"
        post = prefix + pre.replace(b"llvm::f", b"mason::f")
        lo = pre.index(b"llvm::f")
        hi, post_lo = lo + len(b"llvm::f"), lo + len(prefix)
        overlay_id, edits, basis_id, plan, declared = (a * 64 for a in "abcde")
        stores = run / "migrate-store" / "blobs"
        stores.mkdir(parents=True)
        for label, data in (("f", pre), ("0", post)):
            (stores / (label * 64)).write_bytes(data)
        span = {"pre_lo": lo, "pre_hi": hi, "post_lo": post_lo, "post_hi": post_lo + len(b"mason::f")}
        file = {
            "path": path, "pre": {"content": "f" * 64, "size": len(pre)},
            "post": {"content": "0" * 64, "size": len(post)},
            "spans": [{"pre_lo": 0, "pre_hi": 0, "post_lo": 0, "post_hi": len(prefix)}, span],
        }
        overlay = write(run / "overlay.json", {"kind": "OVLY", "sections": {
            "overlay": {"edits": edits, "files": [file], "spellings": []},
        }})
        site = {"path": path, "lo": lo, "hi": hi, "class": "f1.admit_moved"}
        double_label = site | {"class": "f3.anchor_unnamed"}
        other = site | {"lo": 0, "hi": 3, "class": "f2.declarator"}
        round1 = {"round": 1, "basis_id": basis_id, "edit_set_id": "1" * 64, "edit_set_state": "refused"}
        round2 = {"round": 2, "basis_id": basis_id, "edit_set_id": edits, "edit_set_state": "accepted"}
        write(run / "rounds/round-1.json", round1 | {"forced_sites": [site | {"class": "f5.macro_body"}]})
        write(run / "rounds/round-2.json", round2 | {"forced_sites": [site, double_label, site, other]})
        observers = [letter * 64 for letter in "2345"]
        mains = [f"/checkout/llvm/lib/{letter}.cpp" for letter in "abcd"]
        rounds = [round1, round2]
        summary_path = run / "summary.json"
        summary = {
            "units": [{"observer": o, "main_path": m} for o, m in zip(observers, mains)],
            "overlay": overlay_id, "changed_files": [path], "rounds": rounds,
            "line_directives": 0, "plan_state": "complete", "stop_reason": "refusal_free",
        }
        write(summary_path, summary)
        outcomes = ["verify_rejected", "verify_rejected", "clang_rejected", "wrong"]
        cause = f"llvm/include/Shared.h:2:{lo + 2}: error: changed name"
        result = write(run / "result.json", {
            "rounds": rounds, "totals": {"total": 4},
            "units": [{"observer": o, "outcome": s, "cause": cause if s == "clang_rejected" else None}
                      for o, s in zip(observers, outcomes)],
        })
        finding = {
            "kind": "changed", "name": "call()", "where": {
                "pre": {"file": path, "line": 1, "column": lo + 1},
                "post": {"file": path, "line": 2, "column": lo + 2},
            },
        }
        write(run / "verify-report.json", {
            "report": "slip.verify.v1", "plan": plan, "declared": declared, "overlay": overlay_id, "round": 1,
            "findings": {"groups": [finding | {"first": mains[1], "observers": 2}]},
        })
        shard_dumps = run / "shards"
        write(shard_dumps / f"{observers[0]}.json", {"kind": "SHRD", "sections": {
            "header": {"observer": observers[0], "phase": "verify", "round": 1},
            "binding": {"overlay": overlay_id, "declared": declared},
            "verdict": {"findings": [finding]},
        }})
        clang = write(run / "diagnostics.json", {"overlay": overlay_id, "units": [{
            "observer": observers[3], "diagnostics": [{"path": path, "lo": post_lo, "hi": post_lo + 1}],
        }]})
        args = argparse.Namespace(
            run=run, result=result, overlay_dump=overlay, shard_dumps=shard_dumps, slip=None,
            verify_report=None, clang_diagnostics=clang, clang_text_is_physical=True,
            path_map=["llvm=/checkout/llvm"], pre_from_source=False,
        )
        report = attribute(args)
        self.assertEqual(report["accepted_forced"]["distinct_sites"], 2)
        self.assertEqual(report["associated_forced"]["distinct_sites"], 1)
        self.assertEqual(report["associated_forced"]["by_class"],
                         {"f1.admit_moved": 1, "f2.declarator": 0, "f3.anchor_unnamed": 1})
        self.assertEqual([u["observer"] for u in report["attributed_observers"]],
                         [observers[0], observers[2], observers[3]])
        self.assertEqual(report["attributed_observers"][0]["matches"][0]["methods"],
                         [("post", "covered_applied_edit"), ("pre", "original_range")])
        self.assertEqual(report["unattributed_by_outcome"], {"verify_rejected": 1})
        geometry = Geometry(json.loads(overlay.read_text()), {path}, Paths([]), [run / "migrate-store"])
        self.assertEqual(list(geometry.project(Range(path, lo + 1, hi))), [])
        self.assertEqual(list(geometry.project(Range(path, 0, 3))),
                         [(Range(path, len(prefix), len(prefix) + 3), "applied_unchanged_gap")])
        write(summary_path, summary | {"line_directives": 1})
        self.assertEqual(attribute(args)["unattributed_by_outcome"], {"verify_rejected": 1, "clang_rejected": 1})
        write(summary_path, summary | {"overlay": None})
        self.assertEqual(attribute(args)["status"], "no_accepted_overlay")


if __name__ == "__main__":
    unittest.main()
