#!/usr/bin/env python3
"""Join exact split query answers to the original refusing readers."""

import argparse
from collections import Counter, defaultdict
import csv
from pathlib import Path
import re


def by_site(path):
    rows = defaultdict(set)
    with path.open(newline="") as stream:
        for row in csv.DictReader(stream, delimiter="\t"):
            site = tuple(row[field] for field in ("round", "path", "lo", "hi"))
            rows[site].add(row["observer"])
    return rows


def projected_answers(root, original_readers):
    by_reader = defaultdict(set)
    for trace in sorted(root.glob("round-*/*.trace")):
        round_number = trace.parent.name.removeprefix("round-")
        observer = trace.stem
        with trace.open() as stream:
            for line in stream:
                if not line.startswith("wp218_projection\t"):
                    continue
                _, path, lo, hi, _tier, answer = line.rstrip("\n").split("\t", 5)
                site = (round_number, path, lo, hi)
                if observer in original_readers.get(site, ()):
                    by_reader[site, observer].add(answer)
    return by_reader


def classify(reader_answers):
    if not reader_answers or any(not answers for answers in reader_answers):
        return "incomplete"
    if all(answers == {"no_session"} for answers in reader_answers):
        return "no-session"
    if any(any(not answer.startswith("Ok(") for answer in answers) for answers in reader_answers):
        return "mixed-or-refusal"
    if len(set.union(*reader_answers)) != 1:
        return "different-spellings"
    return "common-certified-spelling"


def answer_class(answer):
    if answer.startswith("Ok("):
        return "certified"
    refusal = re.match(r"Err\((\w+)", answer)
    if refusal:
        return f"query:{refusal[1]}"
    if answer.startswith("session_refused:"):
        reason = re.search(r"reason: (\w+)", answer)
        if reason:
            return f"session:{reason[1]}"
        return "session:unknown"
    if answer.startswith("session_error:"):
        return "session:error"
    return answer


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("roster", type=Path)
    parser.add_argument("replay", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--site-observers", type=Path)
    args = parser.parse_args()
    original = by_site(args.site_observers or args.replay / "site-observers.tsv")
    projected = projected_answers(args.replay, original)
    args.output.mkdir(parents=True, exist_ok=True)
    keys = {}
    site_states = {}
    key_states = defaultdict(set)
    site_answers = {}
    key_answers = defaultdict(set)
    with (
        args.roster.open(newline="") as src,
        (args.output / "projection-sites.tsv").open("w", newline="") as dest,
    ):
        emit = csv.writer(dest, delimiter="\t", lineterminator="\n")
        emit.writerow(("key", "round", "path", "lo", "hi", "recorded", "answered", "state", "answers"))
        for row in csv.DictReader(src, delimiter="\t"):
            site = tuple(row[field] for field in ("round", "path", "lo", "hi"))
            readers = [projected[site, reader] for reader in original[site]]
            state = classify(readers)
            terminal = row["key"]
            keys[terminal] = row["unit"], row["key_classes"]
            site_states[site] = state
            key_states[terminal].add(state)
            answers = set().union(*readers)
            classes = {answer_class(answer) for answer in answers}
            site_answers[site] = classes
            key_answers[terminal].update(classes)
            emit.writerow((
                terminal, *site, len(readers), sum(map(bool, readers)), state,
                " | ".join(sorted(answers)),
            ))
    with (args.output / "projection-keys.tsv").open("w", newline="") as dest:
        emit = csv.writer(dest, delimiter="\t", lineterminator="\n")
        emit.writerow(("key", "unit", "adoption_classes", "projection_states"))
        for key, (unit, classes) in sorted(keys.items()):
            emit.writerow((key, unit, classes, "|".join(sorted(key_states[key]))))
    with (args.output / "projection-answers.tsv").open("w", newline="") as dest:
        emit = csv.writer(dest, delimiter="\t", lineterminator="\n")
        emit.writerow(("answer", "sites", "keys"))
        site_totals = Counter(answer for answers in site_answers.values() for answer in answers)
        by_key = Counter(answer for answers in key_answers.values() for answer in answers)
        for answer, count in sorted(site_totals.items()):
            emit.writerow((answer, count, by_key[answer]))
    print("scope\tstate\tcount")
    for state, count in sorted(Counter(site_states.values()).items()):
        print(f"site\t{state}\t{count}")
    for states, count in sorted(Counter(tuple(sorted(states)) for states in key_states.values()).items()):
        print(f"key\t{'|'.join(states)}\t{count}")


if __name__ == "__main__":
    main()
