#!/usr/bin/env python3
"""Find candidate pin ranges that could not defer through the D-1 judge."""

import argparse
import csv
from collections import defaultdict
from pathlib import Path


CORPUS = b"/build/slip-helper/corpus"


class Decoder:
    def __init__(self, data):
        self.data = data
        self.offset = 0

    def take(self, n):
        end = self.offset + n
        if end > len(self.data):
            raise ValueError("truncated judge offer")
        result = self.data[self.offset:end]
        self.offset = end
        return result

    def uv(self):
        result = 0
        for shift in range(0, 64, 7):
            byte = self.take(1)[0]
            result |= (byte & 0x7F) << shift
            if byte < 0x80:
                return result
        raise ValueError("invalid judge offer integer")


def judge_sites(path, round_number):
    # The archive redacts the prefix in the binary sidecar without changing
    # its length varint. Restore that prefix before reading an offer.
    decoder = Decoder(path.read_bytes().replace(b"$CORPUS", CORPUS))
    for _ in range(decoder.uv()):
        name = decoder.take(decoder.uv()).decode()
        decoder.uv()  # file size
        decoder.take(32)  # content digest
        lo, hi = str(decoder.uv()), str(decoder.uv())
        decoder.take(2)  # original stance and starting rung
        for _ in range(decoder.uv()):
            candidate = decoder.take(36)  # rung, key, requirement, certificate, action
            action = candidate[-1]
            if action == 1:
                decoder.take(decoder.uv())
            elif action != 0:
                raise ValueError(f"{path}: invalid judge candidate action {action}")
        yield (round_number, name, lo, hi)
    if decoder.offset != len(decoder.data):
        raise ValueError(f"{path}: trailing bytes after judge offers")


def typed_sites(path, round_number):
    prefix = CORPUS.decode()
    with path.open() as stream:
        for line in stream:
            if line.startswith("wp218\t"):
                _, name, lo, hi, *_ = line.rstrip("\n").split("\t")
                yield (round_number, name.replace("$CORPUS", prefix), lo, hi)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("roster", type=Path)
    parser.add_argument("replay", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    with args.roster.open(newline="") as source:
        possible = {
            tuple(row[field] for field in ("round", "path", "lo", "hi"))
            for row in csv.DictReader(source, delimiter="\t")
            if row["availability"] == "possible"
        }
    readers, unoffered = defaultdict(set), defaultdict(set)
    for trace in sorted(args.replay.glob("round-*/*.trace")):
        round_number = trace.parent.name.removeprefix("round-")
        refusals = possible.intersection(typed_sites(trace, round_number))
        if not refusals:
            continue
        offers = set(judge_sites(trace.with_suffix(".judge"), round_number))
        for site in refusals:
            readers[site].add(trace.stem)
            if site not in offers:
                unoffered[site].add(trace.stem)
    with (args.replay / "site-coverage.tsv").open(newline="") as source:
        recorded = {
            (r["round"], r["path"].replace("$CORPUS", CORPUS.decode()), r["lo"], r["hi"]):
            int(r["recorded"])
            for r in csv.DictReader(source, delimiter="\t")
        }
    if any(len(readers[site]) != recorded[site] for site in possible):
        raise SystemExit("typed refusal counts differ from the original reader counts")
    with args.output.open("w", newline="") as dest:
        writer = csv.writer(dest, delimiter="\t", lineterminator="\n")
        writer.writerow(("round", "path", "lo", "hi", "readers", "without_offer", "first_without_offer"))
        for site, witnesses in sorted(unoffered.items()):
            writer.writerow((*site, len(readers[site]), len(witnesses), min(witnesses)))


if __name__ == "__main__":
    main()
