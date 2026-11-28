09 §3.1: a policy entry that names no entity in any observer is an input error
of the run (status 3, `slip: policy: <entry> names no entity`), caught in round
0 with no files written.
Pre-image: `a.cpp` defines only `legacy::real_fn()`; `policy.txt` names
`stay legacy::does_not_exist()`.
Expected outcome: input error (status 3), tree untouched.
