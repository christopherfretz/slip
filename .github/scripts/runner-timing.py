#!/usr/bin/env python3
"""Record Actions runner pickup and elapsed time during the check job."""

import datetime
import json
import os
import pathlib
import sys
import urllib.request


def read_json(url, token):
    request = urllib.request.Request(
        url,
        headers={
            "Accept": "application/vnd.github+json",
            "Authorization": f"Bearer {token}",
            "X-GitHub-Api-Version": "2022-11-28",
        },
        method="GET",
    )
    with urllib.request.urlopen(request, timeout=10) as response:
        return json.load(response)


def list_jobs(url, token):
    jobs = []
    total = None
    page = 1
    while True:
        result = read_json(f"{url}/jobs?per_page=100&page={page}", token)
        rows = result["jobs"]
        reported = result["total_count"]
        if total is None:
            total = reported
        elif reported != total:
            raise ValueError("job count changed across pages in the Actions response")
        jobs.extend(rows)
        if len(jobs) == total:
            if len({job["id"] for job in jobs}) != total:
                raise ValueError("duplicate job IDs in the Actions response")
            return jobs
        if not rows or len(jobs) > total:
            raise ValueError("inconsistent job count in the Actions response")
        page += 1


def job_timing(job, current_job, attempt_start):
    steps = job["steps"]
    first_step = min(steps, key=lambda step: step["number"], default={})
    created_at = job["created_at"]
    runner_started_at = first_step.get("started_at")
    runner_start = (
        datetime.datetime.fromisoformat(runner_started_at)
        if runner_started_at is not None
        else None
    )
    # On a partial rerun, Actions can give a reused job a new creation
    # timestamp while retaining its original step timestamps.
    reused = runner_start is not None and runner_start < attempt_start
    queue_wait = None
    if runner_start is not None and not reused:
        created = datetime.datetime.fromisoformat(created_at)
        if runner_start >= created:
            queue_wait = (runner_start - created).total_seconds()
    return {
        "id": job["id"],
        "name": job["name"],
        "created_at": created_at,
        "runner_started_at": runner_started_at,
        "completed_at": None if job["name"] == current_job else job["completed_at"],
        "reused": reused,
        "queue_wait_seconds": queue_wait,
    }


def collect():
    env = os.environ
    run_id = int(env["GITHUB_RUN_ID"])
    attempt = int(env["GITHUB_RUN_ATTEMPT"])
    token = env["GITHUB_TOKEN"]
    api = env["GITHUB_API_URL"].rstrip("/")
    repo = env["GITHUB_REPOSITORY"]
    current_job = env["GITHUB_JOB"]
    url = f"{api}/repos/{repo}/actions/runs/{run_id}"
    # The run endpoint has the original creation time, even on a replay.
    run = read_json(url, token)
    run_started_at = run["run_started_at"]
    attempt_start = datetime.datetime.fromisoformat(run_started_at)
    rows = list_jobs(f"{url}/attempts/{attempt}", token)
    jobs = [job_timing(job, current_job, attempt_start) for job in rows]
    if not any(job["name"] == current_job for job in jobs):
        raise ValueError(f"current job {current_job!r} is missing from the Actions response")

    created_at = run["created_at"]
    observed = datetime.datetime.now(datetime.timezone.utc)
    elapsed = (observed - datetime.datetime.fromisoformat(created_at)).total_seconds()
    if elapsed < 0:
        raise ValueError("run creation is later than the timing observation")
    return {
        "run_id": run_id,
        "run_attempt": attempt,
        "created_at": created_at,
        "run_started_at": run_started_at,
        "observed_at": observed.isoformat().replace("+00:00", "Z"),
        "elapsed_seconds": elapsed,
        "jobs": jobs,
    }


def main(argv):
    if len(argv) != 2:
        sys.exit("usage: runner-timing.py <output.json>")
    try:
        timing = collect()
        output = pathlib.Path(argv[1])
        output.parent.mkdir(parents=True, exist_ok=True)
        output.write_text(json.dumps(timing, indent=2) + "\n", encoding="utf-8")
    except (KeyError, OSError, TypeError, ValueError) as error:
        sys.exit(f"runner-timing: {error}")
    print(f"runner-timing: recorded {len(timing['jobs'])} jobs in {output}")


if __name__ == "__main__":
    main(sys.argv)
