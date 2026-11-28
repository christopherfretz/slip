09 §5.2, §5.1 M3: block disposition is folded across observers so two
configurations agree on the header rename while only the configuration that
sees the conditional stayer emits its wrap (both halves inside `#ifdef`).
Pre-image: `-DHAVE_STAYER` sees `{m1, s, m2}` (mixed); default config sees
`{m1, m2}` (movers only).
Post-image: both observers rename `legacy` to `acme`, and `s()` is wrapped
inside `#ifdef HAVE_STAYER` so both configurations compile cleanly.
(Note: 09 §17.4 lists this under M4-M1a; wrapping `s()` also requires M4-M1b.)
