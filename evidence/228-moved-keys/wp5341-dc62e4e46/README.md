Moved-key export on Kiln -1824 preflight ext/wp-5341 dc62e4e46 (exporter e1b26adc8, --compare-kiln; plans from Kiln bc441d23d) on the -218 r1 keeps. key-diff.jsonl: per target, unique keys gone vs the bc441d23d export (86a2c324e) and new keys, with the TUs that list them.

Positional keys embed the absolute source path; for publication those bytes were rewritten in place (same length): the corpus root reads /build/agent-build/corpus. Keys are therefore not byte-identical to a hub replay for the positional ones.
