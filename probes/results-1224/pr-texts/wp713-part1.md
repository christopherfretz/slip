WP-713 (1 of 2): compare what the compiler emits before an image is published

A ladder run now has a second judge. For every command whose compiler reads a
changed file, the source and the image are compiled with that command's own compiler
and flags. The two assembly texts must be the same, entity by entity, once the
names that moved are renamed in the source's. Every reader must be equal, or
the image is not published. The contract is `spec/landed/migrate/WP-713.md`.

This part accepts no reader that was refused before. The second part will
accept readers that verify leaves undecided on equal rows.

Based on the branch of WP-636 (#463).

**What a run needs now**

A run with `--site-ladders` or `--judged-control` needs `c++filt` and every
compiler that the database names. It looks for them before it does any work. If
one is missing the run stops with status 3. A run without ladders needs neither.

- Without `c++filt`, for which there is no option:

  ```
  slip: migrate run: the comparison of what is emitted needs `c++filt`
  ```

- With a `c++filt` that prints one name for two overloads which differ only in
  the kind or the constraint of a template parameter. `llvm-cxxfilt` does so.
  The run gives it eight pairs at the start and stops at the first one that it
  does not keep apart:

  ```
  slip: migrate run: <c++filt> prints `int p<1>()` for both `_Z1pITnDaLi1EEiv` and `_Z1pILi1EEiv`: with it a call that takes the other overload in the image is not seen. The comparison of what is emitted needs a `c++filt` that keeps them apart, as that of binutils 2.44 does
  ```

- Without a compiler (`<n>` is the number of its commands):

  ```
  slip: migrate run: no compiler on this machine for `<as written>` (<n> commands): an image is published only when what the compiler of each command emits is the same. `--compiler <as written>=<path>` names the same compiler at another place; `--allow-not-compiled=<as written>` publishes without the comparison for the commands of one compiler
  ```

- `--compiler <as written>=<path>` runs the same compiler at another place.
  Another major version is refused. It is also the way out for a database that
  gives g++ an option of clang alone, such as `--gcc-install-dir`: g++ refuses
  the option, and every reader is refused as "does not compile". Name a wrapper
  that drops the option.
- `--allow-not-compiled=<as written>` publishes without the comparison for the
  commands of that compiler. The output, the summary and the patch say
  `NOT COMPILED`, and the exit status is 4.

**What changes for a user**

- `--judged-control`: a refused reader no longer ends the run. First the units
  that the difference names stay, once per reader. If the reader is refused
  again, all that it reads stays.
- The output names each such reader, its price and the option that releases it.
  The price counts the units held for that reader. It does not count what the
  fold keeps with them.
- A judged run with refused images can now end `base_verified`, with nothing
  published, where it ended `rejected`.
- The first stay is called narrow, but it can name many units. The run prints the
  price.
- `--site-ladders` alone has no such stay. The run is refused, nothing is
  published, and the reader and the option are named.
- `--publish-unconfirmed=<reader>` publishes with one named reader that is not
  confirmed. The output, the summary and the patch say `NOT CONFIRMED`. The
  exit status is 5, its own.
- If both exceptions apply, the status is 5.

- The output and the summary (`emitted_readers`) count the readers of the last
  image that was judged: compared, without a changed file, not accepted by
  verify, and not compiled. The four add up to all readers.
- The units that a difference names are those of every entity that differs. One
  in which only a text and its length changed names nothing. The JSON test file
  above names one class that way, where it named four. It has such a text too, so
  after that class stays it is equal only if verify accepted a changed string
  for it.

**Why**

The comparison refused all of 406 wrong images that verify alone accepted.
392 of them change their value only under g++ 13, and 14 only under clang 19.
So the comparison runs with the database's own compiler. A second compiler is
extra evidence, never a replacement.

**A file that only the compiler reads**

The front end is one compiler and the command's own may be another. A branch on
`__GNUC__` can lead g++ to a file that the front end never reads for that
command. An edit of that file changed the command's value from 7 to 50, and
nothing saw it. So the compiler decides which files a command reads. Where the
front end's list has no changed file, the compiler is asked for its own (`-M`).
If a changed file is in it, the command is compared like any other: `equal`
publishes, and a difference holds the units back.

The case was not seen in a real run (0 of 405 and 0 of 157 readers), and the
check costs about 1 CPU second per run there:

- Library and its closure, gnu++23, g++ 13: 409 commands, 405 with both lists.
  395 read a changed file by the front end's list, so 10 are asked.
- Library, C++17, clang 19: 161 commands, 157 with both lists. 146 read a
  changed file by the front end's list, so 11 are asked.
- In both, no command reads an owned file that the front end's list lacks. The
  lists differ in system headers only (103 and 115 files). This library does
  not branch on `__GNUC__` in its own files.

A run without ladders does not ask. There the program is still published with
50 (`wp713_known_wrong_a_reader_that_only_the_compiler_sees_in_the_ordinary_mode`).

**Invalid code that only g++ accepts**

```cpp
namespace legacy { namespace v1 { struct S { int v; }; } using namespace v1; }
namespace acme { namespace { typedef int S; } }
int which(legacy::v1::S *) { return 7; }
int which(void *) { return 50; }
int main() { struct legacy::S *p = nullptr; return which(p); }
```

After the move `struct acme::S` is invalid: `S` is also the `int` of the unnamed
namespace. clang 19 refuses it. g++ 13 and 14 take the `int` without a message
and return 50. The front end accepts it, so main publishes this image in all
three modes, the ordinary one, `--site-ladders` and `--judged-control`. This
part refuses it in the last two. It is the first wrong publication of main that
only the second judge catches, with g++ as the compiler of the database. How
often real code has this form was not counted. The ordinary mode still
publishes it, pinned as known wrong; the cure is that the front end refuses the
code.

**Mangled names**

`c++filt` leaves some symbols unread. For those our code looks at the mangled
text, and it reads as little as possible: names with their length in front, as
the ABI writes them. It renames a symbol only where every part that matters has
a place. Anything else refuses the reader by name, and nothing is guessed. It
does not read:

- substitutions (`S_`, `S0_`). If one may stand for the namespace that moves, or
  if the two namespaces have a different depth, the symbol is refused;
- a name inside a longer one: any digits in front that could be a length which
  reaches the root count as one. The only exception is `7__cxx11`, the
  namespace of the library's strings, where it is a name itself. Without the
  exception `7__cxx1112basic_string` reads as a length of 1112;
- unnamed types and lambdas next to a name that moves, where one of them stays;
- operators and expressions in front of a name.

**Two right images that were refused at first**

A run over the library and its closure compared 380 readers: 378 equal, 2
refused. One reason was the length above. The other is how g++ writes sections:
the flags once, at the first mention, and the name alone afterwards.

```cpp
#define TRY(x) said(#x, x)
int main() { return TRY(legacy::f(1000, 2000000000, 3)); }
```

g++ puts a string of 32 bytes or more in another pool. `legacy::f(...)` is long
and `acme::f(...)` is short, so the first mentions change places and the text of
the next section line with them. A section now has the flags of its first
mention. Two first mentions with different flags are still a difference.

A test showed a third. A function template `hv` moves and a function `hv` stays.
A symbol `legacy::hv<legacy::N>(legacy::N)` had no answer, although a name with
template arguments can only be the template. Another template of that name on the
other side is still no answer.

**Limits**

- A run without ladders is not compared. It still publishes wrong images: three
  programs of the tests return 50 and not 7 with g++ 13.
- With a clang database a right image can be refused by name because `c++filt`
  does not read a symbol: a function template with an `auto` parameter that
  moves, whose argument is a lambda of a function that stays. With g++ 13 and 14
  the same program is published. TO FILL: how many comparisons of the library
  and its closure are held back for this reason.
- A translation unit that no edit reaches can still change, if it spells the
  linkage name of something that moves. Each unit is compared with itself only.
- A library or a configuration whose own build is not in the database is not
  compared.
- Only the database's compiler is compared. A value that changes with another
  compiler alone is not seen.
- TO CHECK with the whole run: 7 known wrong images of the tests stay published
  for these reasons, each pinned by its test. In 5 the wrong build is a configuration that no command
  names. 2 are wrong only with g++, and their database names clang. With g++ in
  the database those 2 are refused.
- Eight test files whose macros print their own arguments stay refused by name
  until the second part. A leading `::` appears in their texts. Strings that
  verify accepted against changed pairs that the names do not explain: 92/72,
  71/6, 45/21, 23/1, 17/12, 13/3, 9/5, 6/1.
- Elsewhere such a text is accepted only by count: nothing but strings differs,
  and verify accepted at least as many. It is listed. Which text belongs to
  which change is not checked.
- **Stack slots.** With `-fPIC` g++ 13 and 14 order the slots in which a
  function keeps the addresses of symbols by the names of those symbols. A right
  image is then refused, with a reason such as "`movq 88(%rsp), %rdi` became
  `movq 80(%rsp), %rdi`". In the run over the library and its closure this was 1
  of 388 readers compared, the tests of the JSON code. A program with nine
  variables shows it
  (`wp713_known_loss_stack_slots_in_the_order_of_names`). The price is the stay:
  the units that the difference names, and if it names none or the reader is
  refused again, all that it reads. `--publish-unconfirmed=<reader>` publishes
  without that price. An exchange of slots is not accepted, because the text
  does not say where a stack object ends.
- **A directory that only the compiler reaches.** A right image is refused,
  never a wrong one accepted, with
  "the compiler read … of the source for the image", if the front end's list has
  a changed file, the compiler also reads a directory that the front end does
  not, and a relative path leads from there to another changed file
  (`wp713_a_second_changed_file_that_only_the_compiler_reads`).
- **A refusal that names no unit** holds every unit of the reader's own main
  file that moves. If there is none, it holds all that the refused readers
  read. That is wide: 992 units for one test file of the library and its
  closure. `--publish-unconfirmed=<reader>` publishes instead.
- Of the units that move in that library, 1,682 of 7,688 are read by the two
  files it refuses.
- The names are read from the text that `c++filt` makes. The proper reader of
  mangled names is the front end's, and it has none yet
  (`docs/requests/kiln-workarounds.md`). See "Mangled names" for what our own
  code reads and does not read.
- What a compile gave is kept for the run and used again while the files it read
  are the same. Nothing is kept between runs. The compiler is known by its path,
  its version line and the content of the program that the command names, all
  read once at the start. A compiler that is replaced during a run is not
  noticed, and neither is what it starts (`cc1plus`, `as`, the compiler behind a
  wrapper).
- The files an image adds are not looked for, because an image adds none: an
  overlay only replaces files that exist (`OverlayFile`), and the image cannot
  be laid out for a file without a source (`Tree::build`).

**Tests that turn**

21 tests published a wrong value in a ladder or judged run. They now assert the
refusal and its reason. One more loses a right image, the last of the list. Each keeps its values in the comment.

- `lost_calls`: 6. A constructor function, a destructor function, a static
  member, a variable template, a rejected candidate, a weak assembler name.
- `definitions_without_a_row`: 5. Four with a friend, one with a label or a
  section from a templated body.
- `wp603`: 4. A dependent call, a plain call, the start of the expansion, and a
  position read at run time.
- `wp630`: 6. Four of them still publish some images. The test names those
  images. Source and image give the same value there with clang 19, g++ 13 and
  g++ 14.

- `derived_rows`: 1 program, `closure_value_23`, which was right and is now not
  published by the judged engine. It is the limit above: a clang database and a
  symbol that `c++filt` does not read.

- `wp584_a_split_between_two_readers_is_not_published`: only the summary turns.
  `accepted` of `b.cpp` is false now, because the image calls `acme::f` there
  while the other file still defines `legacy::f`. The test itself shows that
  this image does not link. The run ends as before, with nothing published.

TO FILL: the rest of the whole run of `migrate_run` on the final commit.

**Checks**

TO FILL.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
