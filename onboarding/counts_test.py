#!/usr/bin/env python3
"""Tests of counts.py: `python3 counts_test.py`.

The leak test puts paths, names and quoted code into every field and every key
of every file that counts.py reads, and checks that none comes out.
"""

import contextlib
import io
import json
import os
import re
import stat
import subprocess
import sys
import tempfile
import unittest

import counts

HOSTILE = [
    "/srv/secret_project/SecretFile.cpp",
    "secretns::SecretClass::secretMember<int>",
    "no member named 'secretMember' in 'secretns::SecretClass'",
    "ok secretWord", "S6:secretArm", "secret,macro_body", "unaccounted secret/word",
    "ExprKind/SecretExpr", "secret: secret", "\u0441\u0435\u043a\u0440\u0435\u0442 secret",
    "secret\nsecret 5", "",
]

PARSE_OUT = """plan 0123abcd
observers 3
closed_world true
excluded not_a_compile 0
excluded missing_file 2
selected 3
shard ok 1
shard diagnosed 1
shard rejected 0
shard failed 1
job completed 2
job killed_time 1
wall 12.345
peak_rss 2097152 secret/a.cpp
run /secret/run
"""

PARSE_ERR = """slip: diagnosed: secret/a.cpp: secret/ambiguous.h:3:4: no member named 'secret' in 'deduced'
slip: failed: secret/b.cpp: killed: exceeded the observer timeout of 3s
"""

SUMMARY = {
    "stop_reason": "verify_rejected",
    "emitted_readers": {
        "readers": 8, "compared": 4, "no_changed_file": 2,
        "not_accepted_by_verify": 1, "not_compiled": 1, "undecided": 2,
        "decided_by_records": 3, "accepted_undecided": 3,
        "decided_by_compiler": 2, "refused": 2,
    },
    "emitted": [{"result": "equal", "main": "secret"}] * 3 + [
        {"result": "refused", "reason": "secret", "first": "secret"},
        {"result": "not compiled", "compiler": "secret"}],
    "unconfirmed": [{"now": "refused", "main": "secret", "reason": "secret"},
                    {"now": "unchanged", "first": "secret"}],
    "released_by_code_comparison": {
        "rows": {"compiled_here": 4, "not_known_compiled": 2},
        "further_places_may_exist": ["secret"],
    },
    "from": "secret", "changed_files": ["secret/a.h"],
    "rounds": [
        {
            "attempted": {
                "movers": 10, "stayers": 4, "moved_pct": 71.4,
                "by_rule": {"S6:pin": 3, "S4:adl:h_op": 1},
                "pinned_by_class": {"judge": 2, "macro_body,diagnostic": 1},
            },
            "movers": 9, "stayers": 5,
            "stay_seeds_by_rule": {"S1": 1, "S6": 3},
            "sites_by_reason": {"macro_body": 7, "requal_no_evidence": 2},
            "site_ladders": {
                "replans": [{"counts": {"proposed": 72, "unedited": 264}, "basis_id": "secret"},
                            {"counts": {"proposed": 1}}],
                "judged_control": {
                    "stop": "budget_exhausted", "forward_stop": "budget", "judgments": 2,
                    "unpublished": {"readers": "secret"},
                    "stays": [{
                        "units": [{"key": "secret", "name": "secret", "reason": "finding"}],
                        "files": [{"main": "secret", "reason": "file", "why": "secret"}],
                    }],
                    "holds": [{
                        "plan": 2, "state": "cleared",
                        "keys": [{"name": "secret", "key": "secret", "why": "finding"}],
                        "tied": [{"name": "secret", "edge": "friend_first"}],
                        "origin": [{"reader": "secret", "kind": "diagnostic"}],
                    }],
                },
            },
        },
        {"movers": 8, "stayers": 6},
    ],
    "stayer_census": {
        "movers": 8, "stayers": 6, "followers": 0, "unexplained": 0,
        "by_rule": {"hold:tie:friend_first": 2, "-:unexplained": 1},
        "pinned_by_class": {"judge": 2, "hold:inputs": 84, "hold:tie:fold": 3, "hold:emitted": 1,
                            "spell_rejected:destructor_conflict": 1,
                            "spell_rejected:requal_no_evidence,anchor_unnamed": 2,
                            "spell_rejected:unnoted": 4},
        "rows": [{"name": "secret"}],
    },
    "phases": {"plan": {"wall_ns": 5000000, "peak_rss_max": 1048576, "peak_rss_sum": 1}},
}

# What a run with `--outcome-digest only` adds to its summary.
DIGEST = {
    "decided_by_records": 0, "decided_by_compiler_equal_rows": 0,
    "decided_by_compiler_differing_rows": 0, "not_decided": 1, "decided_by_digest": 5,
    "decided_by_digest_over_records": 3, "front_end_reading_only": 8,
    "digest_table": {
        "accepted": {"equal": 5, "equal_in_core": 0, "different": 0, "unknown": 1},
        "undecided": {"equal": 2, "equal_in_core": 1, "different": 0, "unknown": 0},
        "refused": {"equal": 0, "equal_in_core": 2, "different": 0, "unknown": 0},
        "secret": {"equal": 9},
    },
    "decided_by_digest_as": {"equal": 5, "equal_in_core": {"name_text": 1, "spelled_text": 2,
                                                           "secret": 4}},
    "refused_over_records": {"readers": 0, "named": []},
    "records_accept_digest_unknown": {"readers": 1,
                                      "named": [{"reader": "secret.cpp", "why": "secret"}]},
    "digest_equal_but_refused": {"readers": 0, "named": []},
    "digest_unknown_reasons": [{"reason": "secret", "rows": 0, "readers": 1}],
    "openings_not_written": 2, "openings_not_written_movers": ["secretns::secret"],
    "plan_gaps": 1,
    "waived_name_text": {"readers": 1, "rows": 4, "reason": "secret",
                         "items": [{"reader": "secret.cpp", "name": "secret"}]},
    "accepted_spelled_text": {"readers": 2, "rows": 30,
                              "items": [{"reader": "secret.cpp", "name": "secret"}]},
}

LADDERS = {"map_round": 1, "verify_round": 4, "site_ladders": {"secret": "secret"}}

SHARDS = [
    {"sections": {"outcome": {"status": "ok"}, "verdict": {"kind": "verified"}}},
    {"sections": {"outcome": {"status": "ok"}, "verdict": {"kind": "mismatch"}, "causes": {}}},
    {"sections": {"outcome": {"status": "diagnosed", "message": "secret"}}},
    {"sections": {
        "outcome": {"status": "ok"}, "verdict": {"kind": "mismatch"},
        "causes": {"names": ["secret"], "not_waived": [
            {"rule": "r3", "cause": "unaccounted substitution/row-miss",
             "kind": "deduction", "keys": 9},
            {"rule": "r2", "cause": "unsupported ExprKind/CXXSpliceExpr",
             "kind": "operands+function", "keys": 1},
        ]},
    }},
]

# Every field that holds text holds "secret" where the script knows no word for it.
CONFLICTS = {
    "version": 1, "owned": 40, "proposed": 30, "declared_stays": 2,
    "readers": {"total": 12, "accepted": 6, "not_parsed": 3, "refused": 2, "no_verdict": 1},
    "classes": {"collision/declaration": 1, "proof": 1, "secret": 1}, "conflict": 1, "gap": 3,
    "decided_by_records": 4, "decided_by_compiler_equal_rows": 2,
    "decided_by_compiler_differing_rows": 0, "not_decided": 6,
    "look_past": {"plans": 2, "stays": ["secretns::secret"], "refused": "secret"},
    "tool_gaps": [{"id": "secret", "what": "secret"}],
    "items": [
        {"id": "secret", "class": "collision/declaration", "kind": "sema_redefinition",
         "label": "conflict", "state": "looked_past", "order": 1, "seen_past": ["secret"],
         "tried": [{"spelling": "secret::secret", "refuted_by": ["secret"]}],
         "blocks": "not_parsed",
         "readers": {"count": 3, "first": ["secret.cpp"], "witness": "secret",
                     "named": [{"reader": "secret.cpp", "first_error": "secret"}]},
         "place": {"file": "/srv/secret.h", "line": 3, "column": 5, "image": {"file": "secret"}},
         "declaration": "class secret;", "symbol": "_Z6secret", "message": "secret",
         "entities": [{"name": "secret", "kind": "secret", "key": "secret", "role": "subject",
                       "side": "moves", "owned": True, "local_to": "secret"}],
         "evidence": "secret", "keys": {"rule": "secret", "image": "secret"},
         "resolutions": [
             {"step": "rename", "line": "rename secret::a secret_b class",
              "command": "slip rename --from secret", "effect": "secret"},
             {"step": "stay", "line": "stay secret::a", "command": None, "effect": "secret"}],
         "report": "secret"},
        {"class": "collision/binding", "kind": "denotes_other", "label": "conflict",
         "state": "open", "order": 1, "readers": {"count": 2},
         "resolutions": [{"step": "rename", "line": "rename secret::a b", "command": None,
                          "effect": "secret", "needs": "secret"}]},
        {"class": "proof", "kind": "compiled/image_rejected", "label": "gap", "state": "open",
         "order": 2, "after": "secret", "readers": {"count": 2}, "causes": "secret",
         "evidence": {"id": "secret", "digest": [{"secret": "secret"}]},
         "resolutions": [{"step": "stay", "line": "stay @secret", "effect": "secret",
                          "workaround": True}]},
        {"class": "unattributed", "kind": "sema_secret", "label": "gap", "state": "open",
         "order": 1, "readers": {"count": 1}, "place": None,
         "resolutions": [{"step": "rerun", "line": None, "effect": "secret"}]},
    ],
}

# The step times of a run. The file itself has no path and no name.
RUN_TIMES = {
    "version": 1, "end": "exit 1", "last_step": "publication", "wall_s": 585.183,
    "top_process_peak_mib": 1504,
    "steps": [
        {"name": "steps file", "count": 0, "of": "lines", "wall_s": 0.006, "top_process_mib": 9},
        {"name": "store", "count": None, "of": None, "wall_s": 0.002, "top_process_mib": 9},
        {"name": "survey", "count": 157, "of": "units", "wall_s": 55.491, "top_process_mib": 18},
        {"name": "survey, placements: check", "count": 157, "of": "units", "wall_s": 24.479,
         "top_process_mib": 129},
        {"name": "plan 1, read", "count": 157, "of": "readers", "wall_s": 1.736,
         "top_process_mib": 498},
        {"name": "definition sets, re-read 1", "count": 16, "of": "readers", "wall_s": 0.932,
         "top_process_mib": 500},
        {"name": "judgment 1", "count": 157, "of": "readers", "wall_s": 127.176,
         "top_process_mib": 748},
        {"name": "judgment 2", "count": 157, "of": "readers", "wall_s": 107.432,
         "top_process_mib": 1274},
        {"name": "list 2", "count": None, "of": None, "wall_s": 0.5, "top_process_mib": None},
        {"name": "publication", "count": 0, "of": "files", "wall_s": 2, "top_process_mib": 1314},
    ],
}

FAKE_SLIP = """#!%s
import os, sys
assert os.environ["SLIP_HARNESS"] == "1" and sys.argv[1] == "dump"
sys.stdout.write(open(sys.argv[2]).read())
""" % sys.executable


def spoil(value, text):
    """Every copy of `value` in which one string, key or number is `text`."""
    if isinstance(value, dict):
        for key in value:
            changed = {(text if k == key else k): v for k, v in value.items()}
            yield changed
            for inner in spoil(value[key], text):
                yield dict(value, **{key: inner})
    elif isinstance(value, list):
        for i in range(len(value)):
            for inner in spoil(value[i], text):
                yield value[:i] + [inner] + value[i + 1:]
    yield text


class Case(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix="secret")
        self.addCleanup(folder.cleanup)
        self.dir = folder.name
        os.makedirs(self.at("rounds"))
        os.makedirs(self.at("store/shards/0123/verify.4"))
        os.makedirs(self.at("store/shards/0123/verify.5"))
        self.write("slip", FAKE_SLIP)
        os.chmod(self.at("slip"), stat.S_IRWXU)
        self.fill()

    def at(self, name):
        return os.path.join(self.dir, name)

    def write(self, name, text):
        with open(self.at(name), "w", encoding="utf-8") as f:
            f.write(text)

    def fill(self, out=PARSE_OUT, err=PARSE_ERR, summary=SUMMARY, ladders=LADDERS,
             shards=SHARDS):
        self.write("out", out)
        self.write("err", err)
        self.write("summary", json.dumps(summary))
        self.write("conflicts", json.dumps(CONFLICTS))
        self.write("times", json.dumps(RUN_TIMES))
        self.write("rounds/site-ladders-7.json", json.dumps(dict(LADDERS, verify_round=5)))
        self.write("rounds/site-ladders-4.json", json.dumps(ladders))
        for i, shard in enumerate(shards):
            self.write("store/shards/0123/verify.4/%d" % i, json.dumps(shard))
        self.write("store/shards/0123/verify.5/0", json.dumps(SHARDS[0]))

    CENSUS = ["--parse-out", "out", "--parse-err", "err"]
    RUN = ["--summary", "summary"]
    LIST = ["--conflicts", "conflicts"]
    TIMES = ["--run-times", "times"]
    JUDGMENT = ["--rounds-dir", "rounds", "--store", "store", "--slip", "slip"]

    def counts(self, options):
        args = [a if a.startswith("--") else self.at(a) for a in options]
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = counts.run(args)
        return code, out.getvalue(), err.getvalue()

    def check_clean(self, options):
        code, out, err = self.counts(options)
        for line in out.splitlines():
            label, _, value = line.rpartition(" ")
            self.assertRegex(value, r"\A-?[0-9]+\Z")
            for word in re.split("[ +:]+", label.strip()):
                if not re.match(r"judgment_[0-9]+\Z", word):
                    self.assertIn(word, counts.ALL_WORDS)
        self.assertNotIn("secret", (out + err).lower())
        self.assertEqual(code == 0, err == "")
        if err:
            self.assertIn(err.rstrip("\n"), counts.ERRORS.values())
        return code


class Leaks(Case):
    def test_every_field_of_every_json_file(self):
        for text in HOSTILE:
            for summary in spoil(SUMMARY, text):
                self.write("summary", json.dumps(summary))
                self.check_clean(self.RUN)

    def test_every_field_of_the_list(self):
        for text in HOSTILE:
            for listed in spoil(CONFLICTS, text):
                self.write("conflicts", json.dumps(listed))
                self.check_clean(self.LIST)

    def test_every_field_of_the_step_times(self):
        for text in HOSTILE:
            for times in spoil(RUN_TIMES, text):
                self.write("times", json.dumps(times))
                self.check_clean(self.TIMES)

    def test_every_string_of_the_list_at_once(self):
        def fill(value, text):
            if isinstance(value, dict):
                return {key: fill(inner, text) for key, inner in value.items()}
            if isinstance(value, list):
                return [fill(inner, text) for inner in value]
            return text if isinstance(value, str) else value
        for text in HOSTILE:
            self.write("conflicts", json.dumps(fill(CONFLICTS, text)))
            self.assertEqual(self.check_clean(self.LIST), 0)
            _, out, _ = self.counts(self.LIST)
            self.assertRegex(out, r"(?m)^conflicts kind other +4$")
            for part in re.findall(r"\w{4,}", text):
                if part not in ("macro_body", "member", "named", "unaccounted", "word"):
                    self.assertNotIn(part, out)

    def test_every_field_of_the_judgment(self):
        # The dump of a shard is read in this process: a process for each is slow.
        real = counts.dump
        self.addCleanup(setattr, counts, "dump", real)
        counts.dump = lambda slip, path: counts.obj(
            counts.obj(counts.read_json(path, "slip")).get("sections"))
        for text in HOSTILE:
            for ladders in spoil(LADDERS, text):
                self.fill(ladders=ladders)
                self.check_clean(self.JUDGMENT)
            self.fill()
            for i in range(len(SHARDS)):
                for shard in spoil(SHARDS[i], text):
                    self.write("store/shards/0123/verify.4/%d" % i, json.dumps(shard))
                    self.check_clean(self.JUDGMENT)

    def test_every_word_of_the_census(self):
        for name, whole in (("out", PARSE_OUT), ("err", PARSE_ERR)):
            for match in re.finditer(r"[^\s:]+", whole):
                for text in HOSTILE:
                    self.fill()
                    self.write(name, whole[:match.start()] + text + whole[match.end():])
                    self.check_clean(self.CENSUS)

    def test_errors_print_a_fixed_text(self):
        for options in (
            ["--parse-out", "secret-none", "--parse-err", "err"],
            ["--parse-out", "out"],
            ["--summary", "secret-none"],
            ["--summary", "out"],
            ["--conflicts", "secret-none"],
            ["--conflicts", "out"],
            ["--conflicts", "summary"],
            ["--run-times", "secret-none"],
            ["--run-times", "out"],
            ["--run-times", "summary"],
            ["--secret-option", "secret"],
            ["--rounds-dir", "store", "--store", "store", "--slip", "slip"],
            ["--rounds-dir", "rounds", "--store", "rounds", "--slip", "slip"],
            ["--rounds-dir", "rounds", "--store", "store", "--slip", "secret-none"],
            ["--rounds-dir", "rounds", "--store", "store", "--slip", "out"],
            [],
        ):
            self.assertEqual(self.check_clean(options), 1, options)

    def child(self, options):
        """The standard output and standard error of counts.py as a process of its own."""
        args = [a if a.startswith("--") else self.at(a) for a in options]
        done = subprocess.run([sys.executable, counts.__file__] + args, stdin=subprocess.DEVNULL,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        return done.returncode, done.stdout.decode("utf-8"), done.stderr.decode("utf-8")

    def test_what_slip_says_about_a_shard_does_not_come_out(self):
        self.write("slip", "#!%s\nimport sys\nsys.stderr.write('slip: ' + sys.argv[2] + "
                           "': BadMagic secret\\n')\nsys.stdout.write('secret')\nsys.exit(1)\n"
                   % sys.executable)
        code, out, err = self.child(self.JUDGMENT)
        self.assertEqual((code, out, err), (1, "", counts.ERRORS["slip"] + "\n"))

    def test_an_error_that_nobody_foresaw_prints_a_fixed_text(self):
        real = counts.count_summary
        self.addCleanup(setattr, counts, "count_summary", real)

        def fails(summary):
            raise RuntimeError("/srv/secret_project/SecretFile.cpp")
        counts.count_summary = fails
        code, out, err = self.counts(self.RUN)
        self.assertEqual((code, out, err), (1, "", counts.ERRORS["internal"] + "\n"))
        for kind in (KeyError, OSError, UnicodeError, RecursionError, AssertionError):
            def fails(summary, kind=kind):
                raise kind("/srv/secret_project/SecretFile.cpp")
            counts.count_summary = fails
            self.assertEqual(self.counts(self.RUN), (1, "", counts.ERRORS["internal"] + "\n"))

    def test_emit_refuses(self):
        for label, value in (("secret", 1), ("shard secret", 1), ("shard ok", "1"),
                             ("shard ok", 1.5), ("shard ok", True), ("shard ok", None),
                             (None, 1), ("shard ok\nsecret", 1), ("shard/ok", 1),
                             ("judgment_0", 1), ("judgment_1secret", 1), ("judgment_", 1),
                             ("judgment_1\n", 1)):
            with self.assertRaises(counts.Stop):
                counts.emit(label, value)

    def test_every_word_is_in_the_script(self):
        with open(counts.__file__, encoding="utf-8") as f:
            text = f.read()
        for word in counts.ALL_WORDS:
            for part in word.split("/"):
                self.assertIn(part, text)


class Values(Case):
    def lines(self, options):
        code, out, err = self.counts(options)
        self.assertEqual((code, err), (0, ""))
        return dict(re.match(r"(.*?) +(-?[0-9]+)\Z", line).groups()
                    for line in out.splitlines())

    def test_census(self):
        got = self.lines(self.CENSUS)
        want = {"command listed": "5", "command taken": "3", "command excluded missing_file": "2",
                "shard ok": "1", "job killed_time": "1", "census wall_ms": "12345",
                "census peak_rss_mib": "2", "refused_unit total": "2",
                "refused_unit diagnosed no_member": "1", "refused_unit failed timeout": "1"}
        self.assertEqual({k: got.get(k) for k in want}, want)

    def test_run(self):
        got = self.lines(self.RUN)
        want = {"run_stop verify_rejected": "1", "run rounds": "2",
                "plan_1 attempted movers": "10", "plan_1 attempted by_rule S4:adl:h_op": "1",
                "plan_1 attempted by_class diagnostic+macro_body": "1",
                "plan_1 stay_seeds_by_rule S6": "3", "plan_1 sites_by_reason macro_body": "7",
                "census by_rule hold:tie:friend_first": "2",
                "census by_class hold:emitted": "1",
                "census by_class hold:inputs": "84", "census by_class hold:tie:fold": "3",
                "census by_class spell_rejected:destructor_conflict": "1",
                "census by_class spell_rejected:anchor_unnamed+requal_no_evidence": "2",
                "census by_class spell_rejected:unnoted": "4",
                "first_plan sites proposed": "72", "first_plan sites unedited": "264",
                "judged_control stop budget_exhausted": "1", "judged_control judgments": "2",
                "judged_control forward_stop budget": "1", "judged_control unpublished": "1",
                "judged_control stay_unit finding": "1", "judged_control stay_file file": "1",
                "judged_control hold finding": "1", "judged_control hold tied friend_first": "1",
                "judged_control hold origin diagnostic": "1",
                "phase plan wall_ms": "5", "phase plan peak_rss_mib": "1"}
        self.assertEqual({k: got.get(k) for k in want}, want)
        self.assertFalse([k for k in got if "other" in k.split()], got)

    def test_comparison(self):
        got = self.lines(self.RUN)
        for field, value in SUMMARY["emitted_readers"].items():
            self.assertEqual(got["emitted_readers " + field], str(value))
        self.assertEqual(got["emitted_readers accepted"], "6")
        self.assertEqual(got["emitted_result equal"], "3")
        self.assertEqual(got["emitted_result refused"], "1")
        self.assertEqual(got["emitted_result not_compiled"], "1")
        self.assertEqual(got["unconfirmed_now refused"], "1")
        self.assertEqual(got["unconfirmed_now unchanged"], "1")
        self.assertEqual(got["released_rows compiled_here"], "4")
        self.assertEqual(got["released_rows not_known_compiled"], "2")

    def test_digest(self):
        self.fill(summary=dict(SUMMARY, **DIGEST))
        got = self.lines(self.RUN)
        want = {"run decided_by_records": 0, "run not_decided": 1, "run decided_by_digest": 5,
                "run decided_by_digest_over_records": 3, "run front_end_reading_only": 8,
                "run openings_not_written": 2,
                "run plan_gaps": 1,
                "digest_table accepted equal": 5, "digest_table accepted unknown": 1,
                "digest_table undecided equal_in_core": 1, "digest_table refused equal_in_core": 2,
                "decided_by_digest_as equal": 5,
                "decided_by_digest_as equal_in_core name_text": 1,
                "decided_by_digest_as equal_in_core spelled_text": 2,
                "refused_over_records readers": 0, "records_accept_digest_unknown readers": 1,
                "digest_equal_but_refused readers": 0,
                "waived_name_text readers": 1, "waived_name_text rows": 4,
                "accepted_spelled_text readers": 2, "accepted_spelled_text rows": 30}
        self.assertEqual({k: got.get(k) for k in want}, {k: str(v) for k, v in want.items()})
        self.assertEqual(len([k for k in got if k.startswith("digest_table ")]), 12)
        self.check_clean(self.RUN)
        # A run that did not ask for the digest has none of these lines.
        self.fill()
        got = self.lines(self.RUN)
        self.assertFalse([k for k in got if "digest" in k or k.startswith("run decided")], got)

    def test_the_digest_fields_do_not_leak(self):
        for text in HOSTILE:
            for summary in spoil(DIGEST, text):
                if isinstance(summary, dict):
                    self.fill(summary=summary)
                    self.check_clean(self.RUN)

    def test_the_new_words_of_the_list(self):
        items = [
            {"class": "spelling", "kind": "opening_not_written", "label": "gap", "state": "open",
             "order": 1, "readers": {"count": 0},
             "resolutions": [{"step": "stay", "line": "stay secret::a", "workaround": True}]},
            {"class": "change/name_text", "kind": "name_text", "label": "conflict",
             "state": "waived", "order": 1, "readers": {"count": 2},
             "resolutions": [{"step": "waive-class", "line": "waive-class name-text \"secret\""}]},
            {"class": "proof", "kind": "digest_unknown", "label": "gap", "state": "open",
             "order": 1, "readers": {"count": 1}, "resolutions": []},
        ]
        self.write("conflicts", json.dumps(dict(CONFLICTS, items=items,
                                                decided_by_digest=3,
                                                decided_by_digest_over_records=1)))
        got = self.lines(self.LIST)
        want = {"kind opening_not_written": 1, "kind name_text": 1, "kind digest_unknown": 1,
                "class change/name_text": 1, "root_class change/name_text": 1,
                "ready_step waive-class": 1, "ready_step_workaround stay": 1,
                "decided_by_digest": 3, "decided_by_digest_over_records": 1}
        self.assertEqual({k: got.get("conflicts " + k) for k in want},
                         {k: str(v) for k, v in want.items()})
        self.assertFalse([k for k in got if "other" in k.split()], got)
        self.check_clean(self.LIST)

    def test_a_plan_gap_and_a_namespace_beside_a_function(self):
        items = [
            {"class": "plan", "kind": "unit_unknown", "label": "gap", "state": "refused",
             "order": 1, "readers": {"count": 0}, "resolutions": []},
            {"class": "spelling", "kind": "sema_unexpected_namespace_name", "label": "gap",
             "state": "open", "order": 1, "readers": {"count": 3}, "resolutions": []},
        ]
        self.write("conflicts", json.dumps(dict(CONFLICTS, items=items)))
        got = self.lines(self.LIST)
        want = {"class plan": 1, "root_class plan": 1, "kind unit_unknown": 1,
                "state refused": 1, "kind sema_unexpected_namespace_name": 1}
        self.assertEqual({k: got.get("conflicts " + k) for k in want},
                         {k: str(v) for k, v in want.items()})
        self.assertFalse([k for k in got if "other" in k.split()], got)
        self.check_clean(self.LIST)

    def test_every_refusal_of_a_unit_is_a_plan_gap(self):
        kinds = ("lookup_unknown", "ordinary_lookup_unknown", "extract_refused")
        items = [{"class": "plan", "kind": kind, "label": "gap", "state": "refused", "order": 1,
                  "readers": {"count": 1}, "resolutions": [], "steps_file": "secret"}
                 for kind in kinds]
        self.write("conflicts", json.dumps(dict(CONFLICTS, items=items)))
        got = self.lines(self.LIST)
        want = dict({"kind " + kind: 1 for kind in kinds}, **{"root_class plan": 3})
        self.assertEqual({k: got.get("conflicts " + k) for k in want},
                         {k: str(v) for k, v in want.items()})
        self.assertFalse([k for k in got if "other" in k.split()], got)
        self.check_clean(self.LIST)

    def test_unpublished_comparison(self):
        self.fill(summary={"emitted": None, "unconfirmed": [
            {"now": "refused"}, {"now": "undecided"}, {"now": "not compared"},
            {"now": "secret"}, {"now": ["secret"]}]})
        got = self.lines(self.RUN)
        self.assertFalse(any(k.startswith("emitted_result") for k in got))
        self.assertEqual(got["unconfirmed_now refused"], "1")
        self.assertEqual(got["unconfirmed_now undecided"], "1")
        self.assertEqual(got["unconfirmed_now not_compared"], "1")
        self.assertEqual(got["unconfirmed_now other"], "2")
        self.check_clean(self.RUN)

    def test_missing_or_partial_comparison(self):
        for summary in ({}, {"emitted": None, "emitted_readers": None}):
            self.fill(summary=summary)
            self.assertFalse(any(k.startswith("emitted") for k in self.lines(self.RUN)))
        self.fill(summary={"emitted_readers": {"decided_by_records": True,
                                               "accepted_undecided": 1},
                           "emitted": [{"result": "not confirmed"},
                                       {"result": "not compared, released by option"},
                                       {"result": "secret"}, {"result": ["secret"]}]})
        got = self.lines(self.RUN)
        self.assertNotIn("emitted_readers accepted", got)
        self.assertEqual(got["emitted_result not_confirmed"], "1")
        self.assertEqual(got["emitted_result released_by_option"], "1")
        self.assertEqual(got["emitted_result other"], "2")
        self.check_clean(self.RUN)

    def test_judgment(self):
        got = self.lines(self.JUDGMENT)
        want = {"judgment_1 verify_round": "4", "judgment_1 readers": "4",
                "judgment_1 accepted": "2", "judgment_1 verified": "1", "judgment_1 vbo": "1",
                "judgment_1 rejected": "1", "judgment_1 not_parsed": "1",
                "judgment_1 not_waived r3 : unaccounted substitution/row-miss : deduction": "1",
                "judgment_1 not_waived r2 : unsupported ExprKind other : function+operands": "1",
                "judgment_2 verify_round": "5", "judgment_2 readers": "1"}
        self.assertEqual({k: got.get(k) for k in want}, want)
        self.assertEqual(sum(int(got["judgment_2 " + k])
                             for k in ("verified", "vbo", "rejected", "not_parsed")), 1)

    def test_conflicts(self):
        got = self.lines(self.LIST)
        want = {"items": 4, "root": 3, "later_error": 1, "label conflict": 2, "label gap": 2,
                "root_label conflict": 2, "root_label gap": 1,
                "root_class collision/declaration": 1, "root_class collision/binding": 1,
                "root_class unattributed": 1,
                "class collision/declaration": 1, "class collision/binding": 1,
                "class proof": 1, "class unattributed": 1, "kind sema_redefinition": 1,
                "kind denotes_other": 1, "kind compiled/image_rejected": 1, "kind other": 1,
                "state open": 3, "state looked_past": 1,
                "readers total": 12, "readers accepted": 6, "readers not_parsed": 3,
                "readers refused": 2, "readers no_verdict": 1,
                "blocked_readers_distinct": 6, "blocked_readers_summed_over_items": 8,
                "decided_by_records": 4, "decided_by_compiler_equal_rows": 2,
                "decided_by_compiler_differing_rows": 0, "not_decided": 6,
                "proposed_movers": 30, "declared_stays": 2, "look_past_plans": 2, "tool_gaps": 1,
                "ready_step rename": 1, "ready_step stay": 1, "ready_step_workaround stay": 1,
                "without_ready_step": 2}
        self.assertEqual(got, {"conflicts " + k: str(v) for k, v in want.items()})

    def test_step_times(self):
        got = self.lines(self.TIMES)
        want = {"run_times end exit": 1, "run_times exit_status": 1,
                "run_times last_step publication": 1, "run_times wall_ms": 585183,
                "run_times top_process_peak_mib": 1504, "run_times steps": 10,
                "step steps_file times": 1, "step steps_file wall_ms": 6,
                "step store wall_ms": 2, "step survey wall_ms": 55491,
                "step survey top_process_mib": 18,
                "step survey_placements_check wall_ms": 24479,
                "step plan_read times": 1, "step plan_read wall_ms": 1736,
                "step definition_sets_reread wall_ms": 932,
                # A step that the run took twice: the sum, and the larger size.
                "step judgment times": 2, "step judgment wall_ms": 234608,
                "step judgment top_process_mib": 1274,
                "step list times": 1, "step list wall_ms": 500, "step list top_process_mib": 0,
                "step publication wall_ms": 2000}
        self.assertEqual({k: got.get(k) for k in want}, {k: str(v) for k, v in want.items()})
        self.assertFalse([k for k in got if "other" in k.split()], got)
        self.check_clean(self.TIMES)
        # The steps come in the order of the run.
        _, out, _ = self.counts(self.TIMES)
        order = [line.split()[1] for line in out.splitlines() if " times " in line]
        self.assertEqual(order, ["steps_file", "store", "survey", "survey_placements_check",
                                 "plan_read", "definition_sets_reread", "judgment", "list",
                                 "publication"])

    def test_step_times_of_a_run_that_was_stopped(self):
        steps = RUN_TIMES["steps"][:3] + [{"name": "secret step 3", "wall_s": "secret"}]
        self.write("times", json.dumps({"version": 1, "end": "interrupted", "last_step": "survey",
                                        "wall_s": 31.4, "top_process_peak_mib": None,
                                        "steps": steps}))
        got = self.lines(self.TIMES)
        want = {"run_times end interrupted": 1, "run_times last_step survey": 1,
                "run_times wall_ms": 31400, "run_times steps": 4,
                "step other times": 1, "step other wall_ms": 0}
        self.assertEqual({k: got.get(k) for k in want}, {k: str(v) for k, v in want.items()})
        self.assertNotIn("run_times exit_status", got)
        self.assertNotIn("run_times top_process_peak_mib", got)
        self.write("times", json.dumps(dict(RUN_TIMES, end="failure")))
        self.assertEqual(self.lines(self.TIMES).get("run_times end failure"), "1")
        self.write("times", json.dumps(dict(RUN_TIMES, end="exit secret")))
        self.assertEqual(self.lines(self.TIMES).get("run_times end other"), "1")
        self.check_clean(self.TIMES)

    def test_a_list_without_its_header(self):
        self.write("conflicts", json.dumps({"items": CONFLICTS["items"]}))
        got = self.lines(self.LIST)
        self.assertEqual(got["conflicts blocked_readers_no_total_in_file"], "1")
        self.assertEqual(got["conflicts blocked_readers_summed_over_items"], "8")
        self.assertNotIn("conflicts blocked_readers_distinct", got)
        self.assertNotIn("conflicts not_decided", got)

    def test_the_list_beside_the_summary(self):
        self.write("summary", json.dumps(dict(SUMMARY, stop_reason="conflicts")))
        got = self.lines(self.RUN + self.LIST)
        self.assertEqual(got.get("run_stop conflicts"), "1")
        self.assertEqual(got.get("conflicts items"), "4")

    def test_a_list_that_says_which_items_no_step_helps(self):
        """The list of a later version: items without a step, the digest's reasons, the
        round that made readers worse. A reason's own text and a reader's name never print."""
        items = [
            {"order": 1, "label": "gap", "class": "proof", "kind": "digest_unknown",
             "state": "open", "readers": {"count": 7},
             "digest_reason": "the front end refuses: StayInUnnamedNamespace: zzsecret",
             "step": "none, a gap of the tool (front end)"},
            {"order": 1, "label": "gap", "class": "proof", "kind": "digest_unknown",
             "state": "open", "readers": {"count": 2}, "digest_reason": "zzsecret words",
             "step": "none, a gap of the tool (digest)"},
            {"order": 1, "label": "gap", "class": "stay", "kind": "stay_spreads", "state": "open",
             "step": "none, a gap of the tool (zzsecret)"},
            {"order": 1, "label": "gap", "class": "spelling", "kind": "place_read_two_ways",
             "state": "open", "readers": {"count": 1}},
        ]
        worse = {"kept": True, "gained": 5, "readers": 2, "steps_of_round": 9,
                 "each": [{"reader": "zzsecret", "count": 1}]}
        self.write("conflicts", json.dumps({
            "items": items, "items_without_a_step": 3, "items_total": 4,
            "readers_without_a_verdict": 1, "why_stopped": "zzsecret", "got_worse": worse}))
        got = self.lines(self.LIST)
        want = {"conflicts items_without_a_step": "3", "conflicts items_total": "4",
                "conflicts readers_without_a_verdict": "1",
                "conflicts class stay": "1", "conflicts kind stay_spreads": "1",
                "conflicts kind place_read_two_ways": "1",
                "conflicts gap_of_the_tool front_end": "1", "conflicts gap_of_the_tool digest": "1",
                "conflicts gap_of_the_tool other": "1",
                "conflicts digest_reason StayInUnnamedNamespace": "1",
                "conflicts digest_reason other": "1",
                "conflicts digest_reason_readers StayInUnnamedNamespace": "7",
                "conflicts digest_reason_readers other": "2",
                "conflicts got_worse kept": "1", "conflicts got_worse gained": "5",
                "conflicts got_worse readers": "2", "conflicts got_worse steps_of_round": "9"}
        self.assertEqual({k: got.get(k) for k in want}, want)
        self.check_clean(self.LIST)
        # The same numbers where the summary has them.
        control = dict(SUMMARY["rounds"][0]["site_ladders"]["judged_control"],
                       stop="readers_worse", readers_without_a_verdict=1, got_worse=worse)
        summary = dict(SUMMARY, stay_roots_total=3, stay_followers_total=40,
                       released_by_digest={"readers": 6, "rows": 11},
                       rounds=[dict(SUMMARY["rounds"][0],
                                    site_ladders={"judged_control": control})])
        self.write("summary", json.dumps(summary))
        got = self.lines(self.RUN)
        want = {"judged_control stop readers_worse": "1",
                "judged_control readers_without_a_verdict": "1",
                "judged_control got_worse kept": "1", "judged_control got_worse readers": "2",
                "census stay_roots_total": "3", "census stay_followers_total": "40",
                "released_by_digest readers": "6", "released_by_digest rows": "11"}
        self.assertEqual({k: got.get(k) for k in want}, want)
        self.check_clean(self.RUN)

    def test_words_that_the_lists_lacked(self):
        summary = dict(SUMMARY, stop_reason="pass_abandoned")
        control = summary["rounds"][0]["site_ladders"]["judged_control"]
        control = dict(control, holds=[dict(control["holds"][0],
                                            origin=[{"reader": "secret", "kind": "no_answer"}])])
        summary["rounds"] = [dict(summary["rounds"][0],
                                  site_ladders={"judged_control": control})]
        self.write("summary", json.dumps(summary))
        got = self.lines(self.RUN)
        self.assertEqual(got.get("run_stop pass_abandoned"), "1")
        self.assertEqual(got.get("judged_control hold origin no_answer"), "1")
        # The end of a judged control that publishes nothing (WP-942).
        self.write("summary", json.dumps(dict(summary, stop_reason="conflicts")))
        self.assertEqual(self.lines(self.RUN).get("run_stop conflicts"), "1")

    def test_a_word_that_no_list_has_is_counted_as_other(self):
        census = dict(SUMMARY["stayer_census"],
                      pinned_by_class={"hold:zzsecret": 5, "zzsecret:judge": 1, "zzsecret": 2},
                      by_rule={"S9:zzsecret": 7})
        self.write("summary", json.dumps(dict(SUMMARY, stayer_census=census,
                                              stop_reason="zzsecret")))
        got = self.lines(self.RUN)
        want = {"run_stop other": "1", "census by_class hold:other": "5",
                "census by_class other:judge": "1", "census by_class other": "2",
                "census by_rule other:other": "7"}
        self.assertEqual({k: got.get(k) for k in want}, want)

    def test_every_judgment_is_counted_in_the_order_of_the_verify_rounds(self):
        os.makedirs(self.at("store/shards/0123/verify.9"))
        self.write("store/shards/0123/verify.9/0", json.dumps(SHARDS[0]))
        self.write("store/shards/0123/verify.9/1", json.dumps(SHARDS[0]))
        self.write("rounds/site-ladders-1.json", json.dumps(dict(LADDERS, verify_round=9)))
        got = self.lines(self.JUDGMENT)
        rounds = [got["judgment_%d verify_round" % i] for i in (1, 2, 3)]
        self.assertEqual(rounds, ["4", "5", "9"])
        self.assertEqual([got["judgment_%d readers" % i] for i in (2, 3)], ["1", "2"])
        columns = [{label.split(" ", 1)[1] for label in got if label.startswith(of)}
                   for of in ("judgment_2 ", "judgment_3 ")]
        self.assertEqual(columns[0], columns[1])
        self.assertNotIn("judgment_4 verify_round", got)
        self.check_clean(self.JUDGMENT)

    def test_message_classes(self):
        for message, name in (
            ("a.h:1:1: 'b.h' file not found", "missing_header"),
            ("unknown argument: '-fsecret'", "unknown_option"),
            ("implicit instantiation of undefined template 'a'", "incomplete_type"),
            ("no matching function for call to 'ambiguous'", "no_matching_call"),
            ("call to 'f' is ambiguous", "ambiguous"),
            ("constexpr variable 'x' must be initialized by a constant expression",
             "constant_expression"),
            ("static assertion failed due to requirement 'a'", "static_assertion"),
            ("use of undeclared identifier '__builtin_x'", "builtin_or_attribute"),
            ("use of undeclared identifier 'x'", "undeclared"),
            ("killed: resident size 1 bytes exceeded the cap of 1 bytes", "memory"),
            ("the worker ended without answering (SIGSEGV)", "crash"),
            ("ambiguous.h:3:4: something new", "other"),
        ):
            self.assertEqual(counts.message_class(message), name, message)


if __name__ == "__main__":
    unittest.main()
