"""What cargo says about the manifest shapes of `cargo_facts/` (design 265r2).

Run as `python3 -I check_cargo.py` beside `cargo_facts/`, cargo on PATH. It
applies the two build claims of the `metered` lint to every member as if it
were a kernel crate whose kernel file uses the identifiers `std`, `Vec` and
`Cell`, and compares with the expected verdicts.
"""
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
WS = os.path.join(HERE, "cargo_facts")
CARGO = os.environ.get("CARGO") or "cargo"
KERNEL_IDENTS = {"std", "Vec", "Cell", "Option", "Some"}
ALWAYS = {"std", "core", "alloc"}

WANT = {
    "ok": [],
    "root_table": ["root"],
    "root_quoted": ["root"],
    "root_inline": ["root"],
    "root_dotted": ["root"],
    "dep_rename": ["extern std"],
    "dep_libname": ["extern std"],
    "dep_prelude": ["extern Vec"],
    "dep_optional": ["extern std"],
}


def metadata(*extra):
    out = subprocess.run(
        [CARGO, "metadata", "--format-version", "1", "--locked", "--offline", "--all-features", *extra],
        cwd=WS, check=True, capture_output=True, text=True,
    ).stdout
    return json.loads(out)


def claims(meta):
    """Per package name: the violations of the two claims."""
    nodes = {n["id"]: n for n in (meta.get("resolve") or {}).get("nodes", [])}
    got = {}
    for p in meta["packages"]:
        v = []
        # Claim 1: the library target's root is src/lib.rs beside the manifest.
        libs = [t for t in p["targets"] if not set(t["kind"]) & {"bin", "example", "test", "bench", "custom-build"}]
        want = os.path.join(os.path.dirname(p["manifest_path"]), "src", "lib.rs")
        if len(libs) != 1 or libs[0]["src_path"] != want:
            v.append("root")
        # Claim 2: no extern name is std, core, alloc or a kernel identifier.
        for d in nodes.get(p["id"], {}).get("deps", []):
            if d["name"] in ALWAYS | KERNEL_IDENTS:
                v.append("extern " + d["name"])
        got[p["name"]] = v
    return got


def main():
    full = claims(metadata())
    bad = [(n, full.get(n), w) for n, w in WANT.items() if full.get(n) != w]
    for n in WANT:
        print(f"{n:12} {full.get(n)}")
    # What `--no-deps` shows of the library-name route: nothing.
    nodeps = metadata("--no-deps")
    assert nodeps.get("resolve") is None
    dep = next(p for p in nodeps["packages"] if p["name"] == "dep_libname")["dependencies"][0]
    print("--no-deps, dep_libname's dependency:", {k: dep[k] for k in ("name", "rename")})
    assert dep["name"] == "evil_lib" and dep["rename"] is None
    if bad:
        print("MISMATCH", bad)
        sys.exit(1)
    # Without `--all-features` an optional impostor is not in the answer.
    out = subprocess.run([CARGO, "metadata", "--format-version", "1", "--locked", "--offline"], cwd=WS, check=True, capture_output=True, text=True).stdout
    assert claims(json.loads(out))["dep_optional"] == [], "default features"
    print("all as expected")


main()
