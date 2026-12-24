Compare what a compiler emits for the source and for the image of a namespace move, one compile command at a time.

THIS IS VERSION 3. The two versions before it could read a wrong image as `equal`. Their `differs` stand; every `equal` they gave has to be
repeated with this one. What they did not see:
- version 1: the alignment of data (alignas(8) against alignas(64)); one kind of symbol of g++ 16 (reflection arguments), which it guessed at;
- versions 1 and 2: two local variables of one name in one function, exchanged; two targets of a `switch` exchanged, at -O0; with clang also
  another string constant where both are used elsewhere, the exception tables of two functions exchanged, the start-up order of variables at
  -O0, and flags, type, entry size and COMDAT of a section.
The rule since version 3: a label that the compiler made is compared by WHAT IT STANDS FOR (its contents, and what they refer to), never by its
number; a label that nothing defines gives `undecided`. Symbols with one demangled text in one file are told apart by their place.

0. Name the library: --gcc-install-dir=/usr/lib/gcc/<triple>/13 belongs in every command of the database that slip reads. Without it slip,
   like clang, reads the NEWEST libstdc++ on the machine, and g++-13 reads its own: then slip and the compiler judge two libraries. compare.py
   takes the same directory as --gcc-install-dir (given to clang, checked for g++) and prints compiler and library first; quote both.
1. Image: copy the source tree (and the build directory, if it holds generated headers that changed) and apply the run's patch to the copy.
2. Entity map, from the run that made the patch: the file of `slip migrate run --summary <summary.json>`. Its `sides.movers` holds the unit
   ids of what moved. Names for the ids: bash units.sh <slip> <`plan` of summary.json> <--store of that run> <compile_commands.json> > units.txt
   (`slip units --plan <plan> --store <store> --fields`; column 1 is the id). Use the slip binary that made the run: another refuses the plan (a release build: a
   debug one needs many minutes for this).
3. python3 compare.py --db compile_commands.json --tree <source>=<image> [--tree <build>=<image build>] --summary summary.json \
       --units units.txt --cc g++-13 --gcc-install-dir <dir> [--flag=-std=gnu++23] [--only <part of a path>] [--jobs 8] [--out details.json]
   Every command keeps its own flags (without -o, -c, -W*, -g*). --flag adds one to both compiles. Exit code 0: all equal.
4. Output, a line per command: `equal`; `differs` + the first emitted function or variable that differs; `undecided` + a name the entity map
   cannot place; `source/image does not compile` + the error; `not compiled` (assembly files). --out: all differing names, the differing lines
   of the first one, and the strings that changed with the names (type and function names; the unit still reads `equal` when that is all).
5. The script stops when a unit of the run has no line in units.txt: ask for all commands of the run, also when --only compares a few.
6. One program without a run of slip: pair.py (its first lines say how). There YOU name what stays, with --stay.
7. Check of the script itself: python3 selftest.py <slip> <dir> g++-13 clang++-19. Needs: Python 3.9, binutils (c++filt), the compiler, clang++-19
   as the command name in the self-test.

8. `naming_moved` in --out (and in pair.py's details): how many emitted entities of the source name a moved entity in their name or body.
   `emitted`: how many entities the source emits; `entities` also counts the two entries (attributes) and (start-up order).
   With 0, `equal` says nothing about the move: a file with <vector> and one moved struct emits only library constants, and reads `equal`.

What is compared: `python3 walk.py [<compiler> ...]` changes ONE thing at a time in a small program, 71 items, and prints what this script reads,
at -O0 and -O2; the control is the same program twice, always `equal`. The self-test runs it. With g++-13, g++-14 and clang++-19 every item
reads `differs`, or the compiler writes the identical text for both (the table says `same text`: TLS model with clang, a constructor function
whose store clang does at compile time, the cold attribute at -O0).
- yes: section (name, flags, type, entry size, COMDAT group); visibility; weak, internal and common linkage; type of a symbol; alignment and size
  of data, alignment of functions; thread-local, TLS model; initial bytes, strings, floating constants; target and offset of a relocation;
  jump tables; exception tables; type information, vtables; aliases; symbol versions and other top-level assembly; start-up order, priority of
  initialisers, constructor and destructor functions; attributes of a function; an entity on one side only.
- NO, knowingly: .file, .ident, .loc; .size (the contents are compared instead); padding inside a function's code; the pool and the
  alignment of a string constant without a name; a constant that nothing refers to (clang leaves some); the order in which functions and variables stand in the file (the start-up order IS compared).
Any other directive is compared as text.

What `equal` does not see
- What this compiler, at these flags, does not emit: constants nobody uses, static assertions, templates nobody instantiates, discarded
  `if constexpr` branches, inline functions nobody calls. -O0 and -O2 can answer differently: g++ resolves some late calls differently.
- Other configurations: another macro setting, target, standard or library is another run.
- Units outside the database, the linking of units, and which definition the linker keeps when a new one meets the destination's.
- Line numbers and debug information (-g is dropped).
- Whether the emitted code is that of the construct you ask about: it can stand in the same file and emit nothing.
`undecided` for a symbol that c++filt cannot read (g++ 16 writes reflection arguments that no demangler here reads): it is renamed only where
the entity map places every name in it.
What `differs` can report although the program may be right
- At -O0 with g++ 16, a string that reflection makes from a moved name: its text is part of its symbol.
- The length of a type or function name folded into a number.
- At -O3, an instruction order that follows the names.
- Initialisers that really run in another order, without a visible effect. The details then say "the same lines in another order".

Not tested yet: a large tree whose new root already holds other code. Only the 21 small wrong programs of selftest.py have such a destination.

Measured with THIS version, g++-13 with libstdc++ 13 unless said otherwise:
- LLVM's Support, ADT, Demangle and Config moved to a new root that was EMPTY, patch planned at C++17: 157 of 157 units `equal` in each of six
  runs: C++17 and gnu++23, each with the commands' own flags (-O3 -DNDEBUG) and at -O0; g++-14 at C++17; clang++-19 with libstdc++ 13 at C++17.
  4 assembly files are not compared. clang++-19 at gnu++23: 144 `equal`, 13 where the SOURCE does not compile.
  With assertions on (-UNDEBUG) two units read `differs` at -O3 and `equal` at -O0 and -O2, by the limit that follows.
  LIMIT: g++ can choose registers or the order of instructions by the NAME of a namespace, and a right image then reads `differs`. Measured by
  renaming only the namespace in the 148 C++ units, four new names, g++-13: 0 of 592 comparisons at the commands' own flags, 1 at -O2 -DNDEBUG,
  6 at -O3 with assertions, 0 at -O2 with assertions; 3 of 148 units in all (two chose other registers, one another order of instructions). Not
  measured with clang, g++ 14 or g++ 16. Another name for the destination, or -O0, shows whether it is this.
  A unit whose code stands under #ifndef NDEBUG reads `undecided` if the summary was made with -DNDEBUG: use one set of flags for both.
- Assembly of three of those units changed in ONE place by a script (g++-13): 235 calls, numbers and labels, all `differs`. A line of data or
  a directive removed, 120: `equal` only for what the list above names as not compared (padding inside code, the alignment of a string constant); clang++-19: 215
  calls, numbers and labels, all `differs`, and of 120 removed lines 14 `equal`, by the same list.
- 1,694 attack programs at C++20, -O0 and -O2. g++-13: 852 images that change the value, all `differs`; clang++-19: 854, all `differs`.
  Of the images that keep the value g++-13 reads 794 as `differs`, because start-up really runs in another order, and 48 as `equal`.
  The same programs moved to an empty root: all 1,694 `equal` with both compilers at -O0 and -O2.
- AArch64, g++ 14 and clang 19, at C++23: the small programs of programs.py, 21 wrong ones `differs`, 19 right ones `equal`.
- 163 programs with reflection (g++ 16, C++26), -O0 and -O2: none that changes the value reads `equal`. A symbol that c++filt does not read (a
  reflection argument, some constraints) can make a right image `undecided` or `differs`.
