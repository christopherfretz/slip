# WP-450 opening retry after an undefined keyword macro

Build the control at fd99d69ce (Kiln 4c7bc3eef) or its parent 316f48a2e
(Kiln d004f488f). Both have the same Slip sources. Run from this checkout
with a fresh output path and Clang 19 available.

```sh
SLIP=/absolute/path/to/slip bash evidence/450-opening-retry/replay.sh /tmp/one-retry
```

There is one compile command. Only src/dep is read-only. The header
memory.h undefines the keyword macro before opening legacy. The policy
holds Buffer. On both revisions, round one adds two pins and retries
two lookups. Round two adds no pins and retries no lookups. Only m.cpp
changes. Its namespace becomes acme::detail, and main names the function
and argument type through ::acme::detail. Both executables exit zero.
Strict Verify reports verified with two spelling obligations satisfied.

Use the declared.decl produced by migrate run. The default rule set
created by parse alone does not describe this migration.
