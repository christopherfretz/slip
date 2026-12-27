#!/usr/bin/env python3
"""Watch a running Slip closure experiment checkpoint by checkpoint.

Usage:
  watch_closure.py <job> [--poll 15] [--stop-on-alert] [--resume]
                         [--track-map-round] [--track-site Suffix.cpp:682]
                         [--cascade-report-only]
                         [--max-rss-gib 60] [--max-ckpt-bytes 3000000000]
                         [--max-judgments 40]

Exit codes:
  0  - xtask exited normally (all checkpoints logged)
  42 - alert triggered (rejected-reader set changed by > 2, pins appeared/changed,
       map_round first changed, or cascade observed under --cascade-report-only)
  43 - CASCADE STOP triggered and executed (SIGTERM xtask, 20s wait, TERM ppid-1 leftovers)
  44 - SAFETY LIMIT STOP triggered and executed (RSS / ckpt size / judgments exceeded)
"""

import argparse
import glob
import json
import os
import re
import signal
import subprocess
import sys
import time
from collections import Counter
from datetime import datetime
from zoneinfo import ZoneInfo

TZ = ZoneInfo("America/New_York")
WORK_ROOT = os.environ.get("SLIP_WORK_ROOT", os.path.join(os.getcwd(), ".slip-runs"))
DEFAULT_CORPUS_DIR = os.environ.get("SLIP_CORPUS_DIR", os.path.join(WORK_ROOT, "corpus"))


def now_et() -> str:
    return datetime.now(TZ).strftime("%Y-%m-%d %H:%M:%S %Z")


def find_xtask_pid(job: str) -> int | None:
    pat = f"^{re.escape(WORK_ROOT)}/target/{re.escape(job)}/(debug|release)/xtask corpus"
    res = subprocess.run(["pgrep", "-f", pat], capture_output=True, text=True)
    if res.returncode != 0:
        return None
    pids = [int(x) for x in res.stdout.strip().splitlines() if x.strip().isdigit()]
    return pids[0] if pids else None


def pid_alive(pid: int) -> bool:
    try:
        os.kill(pid, 0)
        return True
    except OSError:
        return False


def proc_rss_mb(pid: int) -> float | None:
    try:
        with open(f"/proc/{pid}/status") as f:
            for line in f:
                if line.startswith("VmRSS:"):
                    kb = int(line.split()[1])
                    return kb / 1024.0
    except OSError:
        return None
    return None


def find_coordinator_rss(xtask_pid: int) -> tuple[str, float]:
    """Return (formatted rss string, max single-process RSS in MB among xtask & direct children)."""
    parts = []
    max_mb = 0.0
    xrss = proc_rss_mb(xtask_pid)
    if xrss is not None:
        parts.append(f"xtask={xrss:.0f}MB")
        max_mb = max(max_mb, xrss)
    res = subprocess.run(["pgrep", "-P", str(xtask_pid)], capture_output=True, text=True)
    for line in res.stdout.strip().splitlines():
        if not line.strip().isdigit():
            continue
        cpid = int(line.strip())
        crss = proc_rss_mb(cpid)
        try:
            with open(f"/proc/{cpid}/comm") as f:
                comm = f.read().strip()
        except OSError:
            comm = "child"
        if crss is not None:
            parts.append(f"{comm}({cpid})={crss:.0f}MB")
            max_mb = max(max_mb, crss)
    return (" ".join(parts) if parts else "n/a"), max_mb


def find_store(xtask_pid: int, corpus_dir: str = DEFAULT_CORPUS_DIR) -> str | None:
    matches = sorted(glob.glob(f"{corpus_dir}/llvm/migrate/llvm-mason-{xtask_pid}-*"))
    dirs = [m for m in matches if os.path.isdir(m)]
    return dirs[-1] if dirs else None


def load_observer_map(job: str, store: str, slip_bin: str | None = None) -> dict[str, str]:
    plans = sorted(glob.glob(os.path.join(store, "migrate-store", "plans", "*.plan")))
    if not plans:
        return {}
    slip_bin = slip_bin or f"{WORK_ROOT}/target/{job}/release/slip"
    if not os.path.exists(slip_bin):
        return {}
    res = subprocess.run([slip_bin, "dump", plans[0]], capture_output=True, text=True)
    if res.returncode != 0:
        return {}
    try:
        doc = json.loads(res.stdout)
        out = {}
        for obs in doc.get("sections", {}).get("observers", []):
            oid = obs.get("id")
            path = (obs.get("main") or {}).get("path")
            if oid and path:
                out[oid] = os.path.basename(path)
        return out
    except Exception:
        return {}


def list_checkpoints(store: str) -> list[tuple[int, str]]:
    out = []
    for p in glob.glob(os.path.join(store, "rounds", "site-ladders-*.json")):
        m = re.search(r"site-ladders-(\d+)\.json$", p)
        if m:
            out.append((int(m.group(1)), p))
    out.sort()
    return out


def wait_stable_json(path: str, max_bytes: int | None = None, timeout: float = 60.0) -> tuple[dict, int] | None:
    deadline = time.time() + timeout
    prev_sz = -1
    while time.time() < deadline:
        try:
            sz = os.path.getsize(path)
        except OSError:
            return None
        if max_bytes is not None and sz > max_bytes:
            return {"__oversized__": True}, sz
        if sz > 0 and sz == prev_sz:
            try:
                with open(path) as f:
                    data = json.load(f)
                return data, sz
            except json.JSONDecodeError:
                pass
        prev_sz = sz
        time.sleep(2.0)
    return None


def extract_tracked_site(sl: dict, suffix: str, lo: int):
    rows = []
    for s in sl.get("sites") or []:
        p = s.get("path") or ""
        if p.endswith(suffix) and s.get("lo") == lo:
            rows.append([s.get("rung"), s.get("candidates"), s.get("classes"), s.get("comparison")])
    return rows


def extract_func_line75(store: str, overlay_digest: str | None = None) -> str:
    ov_path = None
    if overlay_digest:
        cand = os.path.join(store, "migrate-store", "overlays", f"{overlay_digest}.ovly")
        if os.path.isfile(cand):
            ov_path = cand
    if ov_path is None:
        ovs = glob.glob(os.path.join(store, "migrate-store", "overlays", "*.ovly"))
        if ovs:
            ov_path = max(ovs, key=os.path.getmtime)
    if ov_path is None:
        return "no_overlay"
    try:
        data = open(ov_path, "rb").read()
        name = b"/lib/IR/Function.cpp"
        if data.count(name) != 1:
            return f"count={data.count(name)}"
        i = data.index(name) + len(name)

        def uv():
            nonlocal i
            v = 0
            for j in range(10):
                b = data[i]
                i += 1
                v |= (b & 127) << (7 * j)
                if b < 128:
                    return v
            raise ValueError("bad uvarint")

        def blob():
            nonlocal i
            size = uv()
            i += 32
            return size, data[i - 32 : i].hex()

        _pre = blob()
        _post_sz, post_dig = blob()
        blob_path = os.path.join(store, "migrate-store", "blobs", post_dig)
        lines = open(blob_path, "r", errors="replace").read().splitlines()
        l75 = lines[74][:180] if len(lines) >= 75 else "<eof>"
        return f"{os.path.basename(ov_path)[:12]}:{l75}"
    except Exception as e:
        return f"err:{e}"


def stop_run(xtask_pid: int, job: str, reason: str, log_fp) -> list[str]:
    my_pid = os.getpid()
    log_fp.write(f"[{now_et()}] STOP ({reason}): sending SIGTERM to xtask pid={xtask_pid}\n")
    log_fp.flush()
    try:
        os.kill(xtask_pid, signal.SIGTERM)
    except OSError as e:
        log_fp.write(f"[{now_et()}] SIGTERM xtask failed: {e}\n")
        log_fp.flush()

    time.sleep(20)
    res = subprocess.run(
        ["ps", "-eo", "pid,ppid,comm,etime,args"],
        capture_output=True,
        text=True,
    )
    leftovers = []
    target_comms = {"slip", "xtask", "make", "clang", "clang++", "clang-19", "clang++-19"}
    forbidden_substrings = ("/opt/tm/", "acp_host", "sandbox_entry", "antigravity", "watch_closure.py", "jobserver.sh")
    other_target_re = re.compile(rf"{re.escape(WORK_ROOT)}/target/([^/]+)/")
    for line in res.stdout.splitlines()[1:]:
        cols = line.strip().split(None, 4)
        if len(cols) < 5:
            continue
        pid_s, ppid_s, comm, etime, args = cols
        if ppid_s != "1":
            continue
        pid = int(pid_s)
        if pid == my_pid or any(bad in args for bad in forbidden_substrings):
            continue
        if comm not in target_comms:
            continue
        m_other = other_target_re.search(args)
        if m_other and m_other.group(1) != job:
            continue
        leftovers.append(f"pid={pid} comm={comm} etime={etime} cmd={args[:120]}")
        try:
            os.kill(pid, signal.SIGTERM)
        except OSError:
            pass
    log_fp.write(f"[{now_et()}] STOP ({reason}) ppid-1 leftovers termed ({len(leftovers)}): {leftovers}\n")
    log_fp.flush()
    return leftovers


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("job")
    ap.add_argument("--poll", type=float, default=15.0)
    ap.add_argument("--stop-on-alert", action="store_true")
    ap.add_argument("--resume", action="store_true")
    ap.add_argument("--track-map-round", action="store_true")
    ap.add_argument("--track-site", default=None, help="Suffix:lo e.g. MicrosoftDemangleNodes.cpp:682")
    ap.add_argument("--cascade-report-only", action="store_true")
    ap.add_argument("--max-rss-gib", type=float, default=None)
    ap.add_argument("--max-ckpt-bytes", type=int, default=None)
    ap.add_argument("--max-judgments", type=int, default=None)
    ap.add_argument("--stop-on-site-offers", action="store_true")
    ap.add_argument("--track-func-line75", action="store_true")
    ap.add_argument("--watch-log-regex", default=None)
    ap.add_argument("--alert-first-n", type=int, default=0)
    ap.add_argument("--reader-delta-threshold", type=int, default=3)
    ap.add_argument("--xtask-pid", type=int, default=None)
    ap.add_argument("--slip-bin", default=None)
    ap.add_argument("--corpus-dir", default=DEFAULT_CORPUS_DIR)
    args = ap.parse_args()

    site_spec = None
    if args.track_site:
        suffix, lo_s = args.track_site.rsplit(":", 1)
        site_spec = (suffix, int(lo_s))

    watch_log = f"{WORK_ROOT}/runs/{args.job}-watch.log"
    state_path = f"{WORK_ROOT}/runs/{args.job}-watch.state.json"

    state = {
        "xtask_pid": None,
        "store": None,
        "seen_rounds": [],
        "prev_readers": None,
        "prev_pins": None,
        "initial_map_round": None,
        "map_round_changed_alerted": False,
        "prev_site_row": None,
        "prev_func_l75": None,
        "cascade_reported": False,
        "seen_offers": [],
        "log_offset": 0,
    }
    if args.resume and os.path.exists(state_path):
        with open(state_path) as f:
            state.update(json.load(f))

    def save_state():
        with open(state_path, "w") as f:
            json.dump(state, f, indent=2)

    with open(watch_log, "a") as log_fp:
        xtask_pid = args.xtask_pid or state["xtask_pid"]
        if args.xtask_pid and state["xtask_pid"] != args.xtask_pid:
            state["xtask_pid"] = args.xtask_pid
            save_state()
            log_fp.write(f"[{now_et()}] ATTACHED xtask_pid={xtask_pid}\n")
            log_fp.flush()
        while xtask_pid is None:
            xtask_pid = find_xtask_pid(args.job)
            if xtask_pid is not None:
                state["xtask_pid"] = xtask_pid
                save_state()
                log_fp.write(f"[{now_et()}] ATTACHED xtask_pid={xtask_pid}\n")
                log_fp.flush()
                break
            time.sleep(2.0)

        obs_map: dict[str, str] = {}
        seen = set(state["seen_rounds"])
        log_re = re.compile(args.watch_log_regex) if args.watch_log_regex else None
        job_log_path = f"{WORK_ROOT}/runs/{args.job}.log"

        while True:
            alive = pid_alive(xtask_pid)

            if log_re is not None and os.path.isfile(job_log_path):
                try:
                    with open(job_log_path, "r", errors="replace") as jf:
                        jf.seek(state.get("log_offset", 0))
                        chunk = jf.read()
                        new_off = jf.tell()
                    if new_off != state.get("log_offset", 0):
                        state["log_offset"] = new_off
                        save_state()
                        matches = [ln for ln in chunk.splitlines() if log_re.search(ln)]
                        if matches:
                            for m_ln in matches:
                                log_fp.write(f"[{now_et()}] LOG_MATCH {m_ln}\n")
                            log_fp.flush()
                            if args.stop_on_alert:
                                print("ALERT LOG_MATCH:\n" + "\n".join(matches), flush=True)
                                return 42
                except OSError:
                    pass

            # Continuous RSS safety check on every poll
            rss_str, max_rss_mb = find_coordinator_rss(xtask_pid)
            if alive and args.max_rss_gib is not None and max_rss_mb > args.max_rss_gib * 1024.0:
                leftovers = stop_run(xtask_pid, args.job, f"rss>{args.max_rss_gib}GiB ({max_rss_mb:.0f}MB)", log_fp)
                print(
                    f"SAFETY_STOP reason=rss rss=[{rss_str}] limit={args.max_rss_gib}GiB leftovers={len(leftovers)}",
                    flush=True,
                )
                return 44

            if state["store"] is None:
                st = find_store(xtask_pid, args.corpus_dir)
                if st:
                    state["store"] = st
                    save_state()
                    log_fp.write(f"[{now_et()}] STORE={st}\n")
                    log_fp.flush()
                    print(f"STORE={st}", flush=True)

            if state["store"] and not obs_map:
                obs_map = load_observer_map(args.job, state["store"], args.slip_bin)

            if state["store"]:
                # Check any checkpoint file size limit before waiting for full parse
                if alive and args.max_ckpt_bytes is not None:
                    for rnd, path in list_checkpoints(state["store"]):
                        try:
                            sz_now = os.path.getsize(path)
                        except OSError:
                            continue
                        if sz_now > args.max_ckpt_bytes:
                            leftovers = stop_run(
                                xtask_pid,
                                args.job,
                                f"ckpt_size>{args.max_ckpt_bytes} ({sz_now}B at ckpt={rnd})",
                                log_fp,
                            )
                            print(
                                f"SAFETY_STOP reason=ckpt_size ckpt={rnd} size={sz_now} "
                                f"limit={args.max_ckpt_bytes} leftovers={len(leftovers)}",
                                flush=True,
                            )
                            return 44

                for rnd, path in list_checkpoints(state["store"]):
                    if rnd in seen:
                        continue
                    loaded = wait_stable_json(path, max_bytes=args.max_ckpt_bytes)
                    if loaded is None:
                        continue
                    doc, sz = loaded
                    if doc.get("__oversized__"):
                        leftovers = stop_run(
                            xtask_pid,
                            args.job,
                            f"ckpt_size>{args.max_ckpt_bytes} ({sz}B at ckpt={rnd})",
                            log_fp,
                        )
                        print(
                            f"SAFETY_STOP reason=ckpt_size ckpt={rnd} size={sz} "
                            f"limit={args.max_ckpt_bytes} leftovers={len(leftovers)}",
                            flush=True,
                        )
                        return 44

                    map_round = doc.get("map_round")
                    sl = doc.get("site_ladders", {})
                    blame = sl.get("blame") or []
                    judgments = len(blame)
                    judge_rounds = sl.get("judge_rounds", 0)
                    pins_list = sl.get("pins") or []
                    pins_n = len(pins_list)
                    pending_n = len(sl.get("pending_pins") or [])

                    latest = blame[-1] if blame else {}
                    ref_counts: Counter[str] = Counter()
                    for row in latest.get("refutations") or []:
                        r = row.get("reader")
                        if r:
                            name = obs_map.get(r, r[:12])
                            ref_counts[name] += 1
                    readers_sorted = sorted(ref_counts.items(), key=lambda kv: (-kv[1], kv[0]))
                    readers_str = ", ".join(f"{k}({v})" for k, v in readers_sorted) if readers_sorted else "none"
                    curr_reader_set = set(ref_counts.keys())

                    max_sites_refuted = max((int(b.get("sites_refuted", 0)) for b in blame), default=0)
                    w_events = (sl.get("withdrawal") or {}).get("events") or []
                    max_w_entities = max((len(e.get("entities") or []) for e in w_events), default=0)
                    w_total_entities = len((sl.get("withdrawal") or {}).get("entities") or [])

                    site_row = extract_tracked_site(sl, *site_spec) if site_spec else None
                    site_str = f" tracked_site={json.dumps(site_row)}" if site_spec else ""
                    func_l75 = (
                        extract_func_line75(state["store"], latest.get("overlay"))
                        if args.track_func_line75
                        else None
                    )
                    func_str = f" func_l75={json.dumps(func_l75)}" if args.track_func_line75 else ""

                    rss_str, max_rss_mb = find_coordinator_rss(xtask_pid)
                    line = (
                        f"[{now_et()}] ckpt={rnd} map_round={map_round} judgments={judgments} judge_rounds={judge_rounds} "
                        f"latest_sites_refuted={latest.get('sites_refuted', 0)} max_sites_refuted={max_sites_refuted} "
                        f"pins={pins_n} pending_pins={pending_n} "
                        f"w_entities={w_total_entities} max_w_event_entities={max_w_entities} "
                        f"size={sz / (1024*1024):.1f}MB rss=[{rss_str}] "
                        f"rejected_readers({len(curr_reader_set)})=[{readers_str}]{site_str}{func_str}"
                    )
                    log_fp.write(line + "\n")
                    log_fp.flush()
                    print(line, flush=True)

                    seen.add(rnd)
                    state["seen_rounds"] = sorted(seen)

                    if alive and args.max_judgments is not None and judgments > args.max_judgments:
                        save_state()
                        leftovers = stop_run(
                            xtask_pid,
                            args.job,
                            f"judgments>{args.max_judgments} (judgments={judgments} ckpt={rnd})",
                            log_fp,
                        )
                        print(
                            f"SAFETY_STOP reason=judgments>{args.max_judgments} judgment={judgments} "
                            f"ckpt={rnd} leftovers={len(leftovers)}",
                            flush=True,
                        )
                        return 44

                    alert_reasons = []
                    if max_sites_refuted >= 1000 and max_w_entities >= 4000:
                        if not args.cascade_report_only:
                            save_state()
                            leftovers = stop_run(xtask_pid, args.job, f"cascade at judgment {judgments}", log_fp)
                            print(
                                f"CASCADE_STOP judgment={judgments} ckpt={rnd} "
                                f"max_sites_refuted={max_sites_refuted} max_w_event_entities={max_w_entities} "
                                f"leftovers={len(leftovers)}",
                                flush=True,
                            )
                            return 43
                        elif not state["cascade_reported"]:
                            state["cascade_reported"] = True
                            alert_reasons.append(
                                f"CASCADE_OBSERVED judgment={judgments} map_round={map_round} "
                                f"rejected_readers_count={len(curr_reader_set)} "
                                f"max_sites_refuted={max_sites_refuted} max_w_event_entities={max_w_entities}"
                            )

                    if args.track_map_round:
                        if state["initial_map_round"] is None:
                            state["initial_map_round"] = map_round
                        elif not state["map_round_changed_alerted"] and map_round != state["initial_map_round"]:
                            state["map_round_changed_alerted"] = True
                            alert_reasons.append(
                                f"map_round_changed={state['initial_map_round']}->{map_round} "
                                f"site_before={json.dumps(state['prev_site_row'])} "
                                f"site_after={json.dumps(site_row)} "
                                f"func75_before={json.dumps(state.get('prev_func_l75'))} "
                                f"func75_after={json.dumps(func_l75)}"
                            )

                    if args.alert_first_n and judgments <= args.alert_first_n:
                        alert_reasons.append(f"first_n_judgment={judgments}")

                    if state["prev_readers"] is not None:
                        prev_set = set(state["prev_readers"])
                        diff = len(curr_reader_set ^ prev_set)
                        if diff >= args.reader_delta_threshold:
                            added = sorted(curr_reader_set - prev_set)
                            removed = sorted(prev_set - curr_reader_set)
                            alert_reasons.append(
                                f"rejected_readers_delta={diff} (+{added} -{removed})"
                            )
                    if state["prev_pins"] is None:
                        if pins_n > 0:
                            alert_reasons.append(
                                f"pins_appeared={pins_n} "
                                f"site_before={json.dumps(state['prev_site_row'])} "
                                f"site_after={json.dumps(site_row)} "
                                f"func75_before={json.dumps(state.get('prev_func_l75'))} "
                                f"func75_after={json.dumps(func_l75)}"
                            )
                    elif pins_n != state["prev_pins"] and pins_n > 0:
                        alert_reasons.append(f"pins_changed={state['prev_pins']}->{pins_n}")

                    if args.max_judgments is not None and judgments == args.max_judgments:
                        alert_reasons.append(f"reached_max_judgments={judgments}")

                    state["prev_readers"] = sorted(curr_reader_set)
                    state["prev_pins"] = pins_n
                    state["prev_site_row"] = site_row
                    state["prev_func_l75"] = func_l75
                    save_state()

                    if alert_reasons and args.stop_on_alert:
                        msg = f"ALERT ckpt={rnd} judgments={judgments} reasons={'; '.join(alert_reasons)} | {line}"
                        log_fp.write(msg + "\n")
                        log_fp.flush()
                        print(msg, flush=True)
                        return 42

                if args.stop_on_site_offers:
                    seen_offers = set(state.get("seen_offers") or [])
                    offer_files = sorted(
                        glob.glob(os.path.join(state["store"], "rounds", "site-offers-*.json"))
                    )
                    for opath in offer_files:
                        bname = os.path.basename(opath)
                        if bname in seen_offers:
                            continue
                        loaded_o = wait_stable_json(opath)
                        if loaded_o is None:
                            continue
                        odoc, osz = loaded_o
                        seen_offers.add(bname)
                        state["seen_offers"] = sorted(seen_offers)
                        save_state()
                        vr = odoc.get("verify_round")
                        intr_offsets = []
                        hb_count = 0
                        null_count = 0
                        for row in odoc.get("sites") or []:
                            st_obj = row.get("site")
                            if st_obj is None:
                                null_count += 1
                            else:
                                sp = st_obj.get("path") or ""
                                if sp.endswith("IntrinsicImpl.inc"):
                                    off = st_obj.get("lo") if st_obj.get("lo") is not None else st_obj.get("at")
                                    intr_offsets.append(off)
                                elif sp.endswith("HashBuilderTest.cpp"):
                                    hb_count += 1
                        oline = (
                            f"[{now_et()}] SITE_OFFERS file={bname} verify_round={vr} size={osz}B "
                            f"intrinsic_count={len(intr_offsets)} intrinsic_offsets={sorted(set(intr_offsets))[:20]} "
                            f"hashbuilder_count={hb_count} site_null_count={null_count}"
                        )
                        log_fp.write(oline + "\n")
                        log_fp.flush()
                        print(oline, flush=True)
                        if any(o in {1812, 1932, 1969} for o in intr_offsets):
                            leftovers = stop_run(
                                xtask_pid,
                                args.job,
                                f"site-offers matched IntrinsicImpl.inc offsets in {bname}",
                                log_fp,
                            )
                            print(
                                f"SITE_OFFERS_STOP file={bname} verify_round={vr} "
                                f"intrinsic_count={len(intr_offsets)} leftovers={len(leftovers)}",
                                flush=True,
                            )
                            return 45
                        if intr_offsets and args.stop_on_alert:
                            print(
                                f"ALERT site-offers {bname} has IntrinsicImpl.inc offsets={sorted(set(intr_offsets))[:20]}",
                                flush=True,
                            )
                            return 42

            if not alive:
                log_fp.write(f"[{now_et()}] xtask pid={xtask_pid} exited; watcher done.\n")
                log_fp.flush()
                return 0
            time.sleep(args.poll)


if __name__ == "__main__":
    sys.exit(main())
