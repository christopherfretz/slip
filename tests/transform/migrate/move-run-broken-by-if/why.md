09 §5.1 M3: any preprocessing directive ends a run of stayers, so `s1` before
`#if FLAG` and `s2` inside `#if FLAG` form two separate runs, each wrapped in
its own conditional group.
Pre-image: `m1()`, `s1()`, `#if FLAG`, `s2()`, `#endif`, `m2()`, with `s1` and
`s2` pinned by S3.
Post-image: `s1` is wrapped before `#if FLAG` and `s2` is wrapped inside
`#if FLAG` so braces stay balanced whether `FLAG` is 0 or 1.
