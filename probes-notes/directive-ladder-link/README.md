# A published image that does not link, with the site ladders

Two programs, `one-directive-between-movers-outside` and `one-directive-first-outside`. `dep/` is read-only, `policy` holds one `stay` line,
`expect` is the program's exit code before and after.

    slip migrate run --from legacy --to acme --owned <dir> --readonly <dir>/dep --policy <dir>/policy --site-ladders --judge-rounds 10 ...

The original links and returns 1. With the ladders the run exits 0 and publishes a patch; the patched image compiles and does not link:
`undefined symbol: acme::user()`. The publication gate counts 2 readers as unverified. Seen on 1e23e3be7. The cause is not traced yet.
