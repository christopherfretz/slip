09 §3.1: a policy entry that names no entity in any observer is an error of the
run (`policy: <entry> names no entity`), caught in round 0 (exit status 2,
usage error, no files written).
Pre-image: `a.cpp` defines only `legacy::real_fn()`; `policy.txt` names
`stay legacy::does_not_exist()`.
Expected outcome: usage error (status 2), tree untouched.
