# Is the code of a moved image the code of the sources?

For an image that a run published although rows of `verify` differ. Two scripts:
`compare_units.py` compiles units of the database on both sides, and
`compare_sections.py` compares every section that the program loads, with its
relocations. The one allowed difference is `from::` before and `to::` after in a
symbol, one symbol for one.

```
# 1. the names that the sources had before the move, from their own build
find <build> -name '*.o' -print0 -o -name '*.a' -print0 | xargs -0 nm -P 2>/dev/null \
  | grep -oE '^_Z[^ ]+' | sort -u > had.txt
# 2. the image
cp -r <sources> <after>; patch -p0 -d <after> < image.patch    # in the folder the patch is relative to
# 3. the comparison
python3 compare_units.py --db <compile_commands.json> --tree <sources> --after <after> \
  --from clang --to llvm --had had.txt --compiler g++-13 --flags=-O2 --out <new folder>
```

`--only <file>` takes one path part per line. If the compiler does not know an
option of the database, leave it out with `--drop='<regex>'`.

What it says: `the sources had this symbol already` is the dangerous one: a
use went from `from::f` to the `to::f` that was there before. A
difference in `.rodata…str` can be a text that a macro made of its argument, such
as `SourceLocation()` against `::to::SourceLocation()`: read it, it is no code.
A compile that fails is printed and counts as a difference.

What it does not see: code that no unit emits, and unwind tables.

`trait/` is a program that the comparison must flag: a read-only trait asks
whether `T() % 1` compiles, and an operator that arrives in its namespace turns
the answer. `bash trait/run.sh <new folder>` compares both sides; `uses.cpp`
returns 5 before and 11 after.
