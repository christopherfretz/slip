# edits — claims, reduce, apply, the verify loop, native rename

Status: draft (M2; reconciled with `spec/api.md` §7 for M3). Implemented
by `slip_model` (the formats), `slip_reduce` (§5, §6), `slip_apply` (§7),
`slip_refactor` (§9), `slip_kiln` (§2.3, §8.4), `slip_script` (§4.8) and
`slip_cli` (§8, §10). Design rationale:
[02-pipeline.md](../docs/design/02-pipeline.md),
[04-macros-and-configurations.md](../docs/design/04-macros-and-configurations.md).
Formats use the encodings and the container of [model.md](model.md); keys,
units and rules are those of [digest.md](digest.md); what "verified" means
is [verify.md](verify.md); what a transform written in C++ may ask for is
[api.md](api.md).

Two producers write what this file specifies: the native rename (§9) and
a programmable transform (`api.md`, M3). Both meet in one format, the
`edits` section of a map shard (§4), and everything after it (reduce,
apply, the verify loop) does not know which of them ran. Where `api.md`
has a name for a thing this file uses that name.

Nothing in this file is trusted. A transform, the reducer and the applier
can each be wrong; what catches them is verification, which takes from them
only the post-image, the declared changes and the spelling obligations
(`verify.md` §2, §10). No rule below makes a wrong edit safe. Each one
either makes a wrong edit less likely, or makes it be reported earlier and
more precisely than verification would report it.

## 1. Principles

1. **Edits are claims.** An observer does not edit. It claims that certain
   bytes of a file should be replaced, or must stay, or cannot be edited.
   Reduce decides from all claims; apply performs; verification judges.
2. **A claim is addressed to bytes of a file of known content.** The file is
   named by real path and content digest (`model.md` §6). No edit is ever
   applied to a file whose bytes do not have that digest.
3. **Determinism.** The edit set, the declared changes, the overlay, the
   post-image and the result are functions of the plan, the transform
   request, the options this file says they record, and the contents of
   the files read. They do not depend on the number of workers, on the
   order in which observers finish, on the time, or on the store's path.
4. **All or nothing per group.** An edit may belong to an atomic group. A
   group is applied whole or not at all. A request can make the whole run
   one group (`indivisible`, §3); a native rename does.
5. **Conservative.** Reduce never applies part of a group, and never
   iterates to rescue what remains after a rejection. Where it repeats a
   step (§5.5) the repetition only rejects ("Open questions").
6. **Byte exact.** Apply changes the claimed bytes and no others. It does
   not reformat, re-encode, or normalise line endings.
7. **The working tree is not touched** until a result permits it and the
   user asks (§7.3).
8. **Identity is content.** A claim, a group, a report and a declaration
   are identified by what they say, never by a number a producer assigned
   or by the order in which it worked (`api.md` §7.6 rule 1).

## 2. Files, ownership and tiers

### 2.1 Ownership

A transform request carries the run's **files**: which files Slip may
edit. Every other file is read-only.

```
Ownership := owned:    list<path>     canonical real paths of directories or files; sorted, no two equal
             readonly: list<path>     the same; sorted, no two equal; none also in `owned`
```

Every entry is a **canonical absolute path**: it starts with `/`, has no
empty, `.` or `..` component, has no NUL byte (no file has one), and has
no trailing `/` unless it is `/` itself. A reader refuses any other entry
(§3). `/` is canonical, an entry that covers every file, but it is not a
file: where a path names a file (an edit set's `files`, an overlay's
`files`, a residue's `file`), a reader refuses `/` too. The entry `/` **covers**
every absolute path; any other entry `e` covers a real path `p` iff `p`
equals `e` or `p` starts with `e` followed by `/` (so `/a/b` covers
`/a/b/x` and not `/a/bc/x`). The **class** of a file is the list that
holds the longest entry covering its real path: **owned** or
**read-only**. A file no entry covers is read-only: system headers,
dependencies, and generated files in a build tree the user said nothing
about.

- An **owned** file may be edited, and a rule may rename the entities
  declared in it (`verify.md` §2.1).
- A **read-only** file is not edited, and its entities keep their
  names: a binary the run cannot see may hold them.
- A **generated** file is in one of the two classes like any other. Listed
  in `owned`, Slip may edit it, and whoever builds the result keeps the edit
  from being written over (`spec/landed/harness/WP-586.md` is how the harness
  does it). Read-only, its entities stay, and so does what owned code
  declares through it (`verify.md` §2.1). Nothing is detected. Because the
  longest matching entry wins across both lists, `--readonly <build>` together
  with `--owned <build>/gen` is the normal form for a build tree that holds
  both generated owned headers and fetched third-party dependencies.
  (WP-118 to WP-1021 there was a third class, `rebuilt`: a file not edited
  that a rule counted as owned.)
- **Unlisted declaring files in `slip migrate` (WP-254, OWN-G2):** while
  a file no entry covers defaults to read-only, `slip migrate` refuses a
  run with an input error naming every file in neither `--owned` nor
  `--readonly` that declares an entity under `--from`,
  so the S1 stay set is an explicit statement of the user rather than an
  accident of an omitted build directory (`migrate.md` §10). Passing
  `--unlisted-readonly` restores the read-only default.

`owned` must not be empty. Entries are made real paths when the
request is built (§10.1); an entry that does not exist is an `Input`
error (so a file the migration will make the generator create can be
covered only by an entry for its directory). Two entries of one length
that cover one path are equal, and an entry is in one list only, so the
longest covering entry is unique.

**One spelling.** Ownership compares bytes, and so does every path a
record names; but some volumes find a name in any case (or any Unicode
normalisation), and the real path such a volume gives keeps the spelling
it was asked for. So a file has **one spelling**: the bytes its
directories list (`read_dir`), component by component from `/` down.
Every place a path enters Slip gives it that spelling, through one
function (`slip_spelling`, `spec/landed/edits/WP-147.md`; enforced
outside `crates/slip_spelling` by `cargo xtask lint`'s `real-path` rule,
`spec/harness.md` §3): the compile
database's main files and the database itself (`cdb.md` §5, §7), every
input of a parse (`model.md` §8.4) and every file a transform unit read
(`api.md` §2.2), and `--owned`, `--readonly`,
`--relative-to`. The
real path (`canonicalize`) is walked:

- a directory need not be listed where it is seen not to fold: a
  component whose every byte is ASCII and which has an ASCII letter finds,
  with the case of every ASCII letter swapped, nothing or another file
  (`lstat`, device and inode), in a directory whose lookups are trusted.
  A directory is trusted when the mount that holds it (in
  `/proc/self/mountinfo`, the line whose mount point is the longest one at
  or above the directory) names the directory's device (`st_dev`, as
  `major:minor`) and is of one of the types `ext2`, `ext3`, `ext4`, `xfs`,
  `btrfs`, `tmpfs`, `f2fs` (local kernel file systems: a lookup's answer
  is the directory's, every time), and every other line of that device is
  of one of them too. The device alone decides nothing: a file system may
  report a device of its own choosing (this workspace's FUSE mount reports
  0:45 where its line says 0:47), and a device no line names, or a
  directory whose holder names another device, is not trusted. `overlay` is not (its answers are its layers', which mountinfo
  does not show cheaply); nor is FUSE (a host mount was seen to answer a
  lookup in another case one time and not the next), NFS, CIFS, 9p or
  virtiofs. Adding a type later is safe; removing one is not. Folding is
  decided per directory, on the directory's own device (ext4, f2fs and
  tmpfs fold per directory), never per mount;
- everywhere else the directory is listed, once per process (once per
  call in apply), and a component passes only when it is, byte for byte, a
  listed name. A component that is not is the listed name that is the
  same file (`lstat`, device and inode), found among the names equal to it
  but for ASCII case, then the non-ASCII names; if neither has it, the
  directory is listed again (once per walk: a file made since the
  listing is a name of the new one), and only then are the rest of the
  names tried, over the fresh listing; a component
  with a non-ASCII byte, or with no ASCII letter in a directory not yet
  decided, always lists its directory (a casefolding directory finds a
  stored `1\u{200B}3` as `13`; it compares a name that is not UTF-8 by its
  bytes, so such a probe proves nothing). A lookup that finds nothing
  never passes a component: the path is **missing**.
- Without `/proc/self/mountinfo` (not Linux) every directory is listed. A
  directory that must be listed and cannot be (search permission without
  read) is an `Input` error, status 3 (for the compile database's main
  files, `cdb.md` §5: the entry is excluded, `missing_file`); on a
  trusted case-sensitive device it is probed, not listed. A listing that
  failed is not kept: the next question lists again.
- What the walk learnt of a directory (its listing, or that it does not
  fold) holds for the directory of that path, as spelled on disk, and that
  identity (device and inode), both: a file system may give a new directory
  the inode number of one removed (`spec/landed/edits/WP-1059.md`).
- **The tree does not change during a run** (a stated limit). The walk
  keeps what it learnt for its life (once per process; once per call in
  apply): on a volume that folds, a file or directory renamed in case
  only, or removed and made again in another case, after the walk passed
  it keeps its old spelling in that process (the old spelling still finds
  it, so nothing tells the walk); on one that does not fold the new name
  is found again (a probe, or a listing made again). A long-lived worker
  then names the inputs of its later shards, and the edits of their
  units, by the old spelling, and those shards' ids differ from a fresh
  process's. Nothing before apply refuses it; apply walks afresh and
  refuses such an edit (`not_canonical`, naming the new spelling), so the
  change fails closed at apply.

Apply checks rather than gives: before any ownership decision a path must
be its own spelling. A path that is not is refused (`not_canonical`,
naming the path given and the spelling on disk when one listed name of
each directory is the file it finds), a path that finds nothing is refused
`stale_file` (apply replaces only files that are there; on a volume that
answers lookups inconsistently "nothing" is the answer that would pass a
read-only file), and nothing is touched. `--write` (§7.3 step 1),
`--patch` (§7.2) and `--recover` check it (`--recover` reports a path
that finds nothing itself, without looking it up again: restoring
creates nothing there). Without this, `src/Vendor/x.h` would pass for a
file of `src/` that a `readonly` entry `src/vendor` carves out, and one
file could be named twice in one overlay.

Where a request's ownership or a declaration's `files` are read for a
run, every entry of the two lists must exist and be its own real
path as spelled on disk (`slip_spelling::real_path`: `canonicalize`,
then the walk above, equal byte for byte to the entry). Otherwise it is
an `Input` error, status 3, naming the entry and either its spelling on
disk or that it does not exist; a missing entry is refused, never
passed. The command line gives entries that spelling, so one that is
not was written by hand or the volume changed, and an entry in another
case than the paths covers none of them (a `readonly` one would protect
nothing). One check (`spec/landed/edits/WP-151.md`), made:

- once per command, before its first job: `map` and `rename` (the
  request they build, before the store is opened), `reduce` and `check`
  (the request of the round), `check`'s and `verify --declared`'s
  declaration (before it is published), and apply's `--write`, `--patch`
  and `--recover` (the request of the edit set; for `--recover`, of the
  overlay the journal names);
- in the worker, each time it reads a request for a map job, or a
  declaration for a verify job (the job fails, `exec.md` §8.4).

Apply checks again, alone, with its own walk and the same predicate
(the entry is its own real path, spelled: `slip_apply`'s `Tree::real_path`
then the walk), before any path is checked against the ownership; it is
the last check before a write, and holds without the command line's.

Two hard links are two names by design: ownership is by path, and a hard
link of a read-only file under an owned directory is owned, as a copy
would be. An overlay still names a file once (§7.1), and apply writes no
file with more than one link (§7.3). A symbolic link is resolved by `canonicalize`. A volume that
numbers one file twice under two spellings (CIFS with `noserverino`, some
FUSE file systems) is not supported: the front end then has two files
where there is one, as clang does.

This is the ownership `api.md` §6.6 rule 6 cites: `is_editable(r)` is
true exactly when `r` is not null and its file is owned.

### 2.2 Tiers

The **tier** of a token the parser saw
([04](../docs/design/04-macros-and-configurations.md) §2):

| Tier | The token's bytes are | M2 |
|---|---|---|
| 0 | written in a file, outside every macro argument | editable |
| 1 | written in a file, inside one argument of one macro invocation, and reached the parser by parameter substitution (the same argument may also be an operand of `#` or `##`: see below) | editable; every substitution is a vote (§4.3) |
| 2 | written in the replacement list of a macro definition | a reference: editable when every expansion is proved to mean the subject (§9.3, WP-1103), else refused (`macro_body`); a declaration's own name: refused (`macro_body`) |
| 3 | made by `##` or `#`, or by a builtin macro | refused (`pasted`) |
| X | not one token of one of the above: a name whose tokens come from different expansions, or from a buffer that is not a file (command-line definitions, predefines) | refused (`crossing`, `not_a_file`) |

Tiers 0, 1 and 2 are those of `api.md` §5.4, and one function gives
their ranges to both producers: `slip_kiln::ranges` (`docs/wp/WP-084.md`,
`docs/wp/WP-369.md`), which gives the file range of a token span and its
tier, or none. Tiers 3 and X, and tier 2 for a producer that does not edit
replacement lists, are this file's names for *why* a name is not edited;
`slip_kiln::sites` finds them (§2.3).

**The range and the tier are Kiln's** (WP-369, macro-site design V2).
Which bytes of a file an edit must replace to replace a range of tokens,
and where those bytes are written, are Kiln's `PpRecord::written_range`
(Kiln WP-4966, Kiln `spec/pp.md` "Written ranges"): the bytes, and their
place, `File`, `Arg` (inside one argument of one invocation) or `Body`
(inside the replacement list of one definition), which is the tier (0, 1,
2). Its `Ok` means that replacing the bytes replaces exactly the span's
tokens, at every landing of them, and nothing else; where that cannot be
said, Kiln refuses (`Mixed`, `Made`, `Directive`, ...), and so does
`slip_kiln::ranges`. A span over a whole invocation that runs `_Pragma`
(`push_macro`, `pop_macro`) or reads `__COUNTER__` is refused: replacing
its bytes would change tokens outside it. Where a token ends is Kiln's
too (Kiln WP-2542: `kiln_lex::token_end_split` with `Ast::split_greaters`,
Kiln `spec/lex.md` "End of a token", "Split `>` tokens"). A `>` split off
`>>`, `>=` or `>>=` to close a template argument list is located at its
single byte rather than refused (`spec/landed/exec/WP-148.md`). Slip has
no rule of its own for any of these, and reads them only from a unit that
kept its preprocessing record; without one there is no range.

So a name that is a whole macro expansion has the bytes its tokens are
written as ([KF3](../docs/requests/KF3-location-utilities.md) §2.1):

- `ID(foo)` with `#define ID(x) x`: Kiln gives `foo`, inside the
  argument, at tier 1 (the bytes of the invocation, `ID(foo)`, until
  WP-369). So does `ID(a + ONE)`: the argument's bytes `a + ONE`, at tier
  1, also when the argument holds an invocation.
- `NAME` with `#define NAME foo`, and a use of `foo` with `#define foo
  foo`: Kiln gives `foo` in the replacement list, at tier 2.
- A span that takes in whole invocations and file text (`2 + ONE + 4`)
  is file bytes, at tier 0, as before.

**A tier-2 range** is the bytes of the span's tokens in the replacement
list: inside it, holding no line break other than a line splice's.
Editing them edits the tokens in every expansion of the definition, so
an edit there is claimed for each expansion (§4.3), and verify answers
its obligation by every expansion's reference (`verify.md` §10.2). The
interim directive-line refusal below (§2.3 `directive`) does not apply
to it (its bytes are on a `#define` line by construction); apply refuses
an edit that writes a line break into a directive (§7.1). Whether a
producer edits a replacement list is its own decision. The migration and
the native rename (WP-1103) do, for a reference, under one proof: the front
end's record of what became of the token in every expansion
(`spec/landed/migrate/WP-373.md` §3, `spec/landed/edits/WP-1103.md` §2).
Without the proof the site is refused (`macro_body`, `pasted`).

A token is tier 1 only if every expansion between its bytes and the parser
is the substitution of a parameter by an argument. An argument that is
itself the name of a macro whose body holds the token gives a tier 2
token. A paste whose other operand is empty makes nothing: the token is
the argument's (`CAT(foo, )` and `CAT(, foo)` with `#define CAT(a, b)
a##b`: `foo` is tier 1).

**An argument also stringised or pasted.** The substituted bytes of an
argument are tier 1, and editable, also when the same argument is an
operand of `#` or `##` in that expansion (`#define SS(x) int x = 0;
const char *s = #x;`, `SS(foo)`). The other product changes with the
edit: the string `"foo"` becomes `"bar"`, `foo##_v` becomes `bar_v`.
That is as designed ([04](../docs/design/04-macros-and-configurations.md)
"Stringised arguments"; "Open questions" below, "A stringised
argument"): the string is a value of the program and is in its unit by
value, so verification reports the unit that holds it as changed
(`mismatch changed`, `pitfalls.md` rows N17 and R15). A pasted name may be
a removed or an added entity, or a name that the image no longer finds;
it may as well be a local variable, a parameter or a label, and then the
image is verified. So the paste is no ground to refuse the edit: the image
is judged.

What the preprocessor made of each copy of an argument is in Kiln's record
(`PpRecord::fates`), so the rename says which edited argument is also
pasted (WP-1102): a `note` report at the argument with the macro and the
made token before and after the edit, and one at the definition of that
macro with the operands. The same pair of notes, without an "after", tells
of a name that is refused because `##` made it (tier 3). The rules and the
lines are in `spec/landed/edits/WP-1102.md`.

Tier 0 and tier 1 are properties of an observer, not of the bytes: the
same bytes are an argument in an observer where the name before `(` is a
macro and plain text where it is a function. A claim therefore carries
the set of tiers it was derived at, and reduce records every tier a site
was claimed at (§5.3).

### 2.3 File ranges

A claim's range is `[lo, hi)` in byte offsets of the file's bytes: the
bytes its content digest is computed over. `slip_kiln::ranges` maps a
Kiln token span to a file range (§2.2). Kiln's offsets are offsets in
its text of the file, which are offsets in the file's bytes exactly when
Kiln changed nothing on loading (`file_recoded` below). Where it gives
none, or the range may not be edited, `slip_kiln::sites` gives the
reason, and the native rename claims a refusal with it (§4.2); a
programmable transform sees a null range or `is_editable` false
(`api.md` §5.4, §6.6) and requests nothing.

| Reason | Condition |
|---|---|
| `macro_body`, `pasted`, `crossing`, `not_a_file` | the tier (§2.2); `crossing` also when the token is written at tier 0 or 1 and Kiln gives no range for it, and when the span is not one token (its range is not the range of the one token at its start: `n::m` with `#define m m` has a range, `n::m`, though `m` is written in a replacement list). `not_a_file` also for a token written directly in a buffer that is not a file (a snippet's in-memory file, the predefines): its row is the tier's, after `crossing` and before `directive` |
| `directive` | the range holds a preprocessing directive or any part of a group that was skipped: replacing it would delete another configuration's text, or leave a conditional unbalanced, and no observer's verification sees either. `slip_kiln::ranges` gives no range for such a span (`api.md` §5.4); a tier-2 range is inside one `#define`'s replacement list, which Kiln's answer guarantees, and meets no other directive (§2.2) |
| `not_owned` | the file is read-only (§2.1) |
| `file_recoded` | the front end's text of the file is not the file's bytes: Kiln replaced invalid UTF-8 when it loaded the file (its load report is not clean), so offsets in the text are not offsets in the file |
| `not_plain` | the bytes of the range are not the token's spelling: the name is written with a universal-character-name, a line splice or a trigraph (before WP-369 also a range that was a macro invocation expanding to the name; Kiln now gives the bytes the name is written as, §2.2) |

When several conditions hold, the reason is the first in the order of the
table. A byte-order mark is part of Kiln's text of a file and shifts no
offset.

## 3. The transform request

Kind `TRFM`, version 2 to 5, deterministic. One required section
`transform` (id 1):

```
Transform := kind:        TransformKind
             ownership:   Ownership           §2.1
             indivisible: bool                every edit of the run is one atomic group (§5.5)
             rename:      opt<Rename>         present iff kind = rename
             script:      opt<Script>         present iff kind = script
             batch:       list<Rename>        version 5 only: two or more renames, and no `rename`

TransformKind := rename = 1 | script = 2

Rename := target:   list<bytes>     §9.1: the qualified name, outermost component first; at least one
          kind:     TargetKind
          new_name: bytes           an identifier
          dependent: Dependent      §9.4: what row 2 does with a name every instantiation binds to a subject
          free_in:  list<list<bytes>>   version 4 only; §9.5: the namespaces `new_name` must be free in too

TargetKind := any = 0 | function = 1 | variable = 2 | class = 3 | any_with_class = 4
            | namespace = 5 | enumeration = 6

Dependent := offer = 0 | refuse = 1 | leave = 2
```

`dependent` (since version 2, `docs/wp/WP-139.md`): `offer` (the
default) proposes dependent sites where the planner has evidence (§9.4
rows 1 and 2); `refuse` refuses dependent names bound to subjects in
instantiations (`refuse(instantiated)`, §9.4); `leave` leaves dependent
names `unresolved`, residue `dependent` (§8.4).
`kind`: `class` and `any_with_class` since WP-944. `any` keeps the meaning a
stored request of it always had (no class), so a request of an older kind
has the bytes, the id and the claims it had. A reader older than WP-944
refuses the two new values (`Malformed`, an unlisted value); the version is
the same. `namespace` (WP-998) and `enumeration` (WP-1065) are two more
values of that sort.
A version-1 request is refused (`model.md` §2, `UnsupportedVersion`):
it has no `dependent`, and reading it as `offer` would change what a
request written before the offering form asked for.

```

Script := id:      digest           the `TransformId` of api.md §2.2
          file:    path             the transform's source file, as given
          options: list<bytes>      the author's options (api.md §2.1 rule 2), in the order given
          steps:   uv               the budgets of api.md §2.5
          bytes:   uv
          depth:   uv
```

Version 3 is retired (WP-1021): it had a third list of paths after
`ownership.readonly`. No request is written as version 3, and a reader
refuses one (`container version 3 is retired`, `UnsupportedVersion`; in
JSON at `version`). Versions 4 and 5 had that list too. Its count is still
there after `readonly`, always 0, so their bytes and ids are what they were;
a reader refuses another count (`the retired third list of files has an
entry`). The JSON rendering has no member for it.

Version 4 (WP-943) is version 2 with
`free_in` after the rename's `dependent`: qualified names, outermost
component first, strictly ascending. A writer writes version 4 exactly
when `free_in` is not empty; a reader reads version 2 as `free_in`
empty and refuses a version 4 request with no entry (`a version 4
container has no free_in entry`), so a request without the option keeps
its bytes and its id. After the rows of `new_name`: an entry without a
component (`the namespace has no component`), or with one that is no name
(the messages of `target`), at `sections.transform.rename.free_in[i]`,
then `free_in is not strictly ascending`.

Version 5 (WP-1005, `spec/landed/edits/WP-1005.md`) is version 4 with
`batch` after `script`, and `rename` absent. A writer writes version 5
exactly when `batch` is not empty; an older reader refuses it. Each entry
has the rows of a single rename, at `sections.transform.batch[i]`, but
its `free_in` may be empty. Fewer than two entries are refused, as are
two with one target or one new name, and a new name that is the last
component of a target of the batch.

Every entry of `ownership` is a canonical absolute path (§2.1); an
entry that is not is `Malformed` at that entry, path
`sections.transform.ownership.owned[i]` or `….readonly[i]`, checked before
the list's order (`spec/landed/edits/WP-060.md` §3).

For a rename: every component of `target` and `new_name` matches
`[A-Za-z_][A-Za-z0-9_]*`, is not a keyword of any C++ standard Kiln
implements, and `new_name` differs from the last component; `indivisible`
is true. (Identifiers outside the basic character set: "Open questions".)

For a script: the coordinator compiles the transform unit once before any
worker starts (`docs/wp/WP-092.md`) and puts the `TransformId` it
computed in the request. A worker whose own compilation of the transform
unit has another `TransformId` (a file of the transform changed during
the run) fails its jobs (`exec.md` §5.4): no shard of that worker is
written under this request. `indivisible` is false unless the command
asks for it (§10.1).

The **request id** is the content id of the container. A map job names
it, and the map shard repeats it (§4), so shards of different requests
are never reduced together. Since the request holds the `TransformId`,
this is the refusal of `api.md` §2.2, which is stated by request id.

## 4. Claims: the `edits` section

Section 32 of a shard of phase `map` (`model.md` §8; it was 17 before
its payload gained `instances`, `docs/wp/WP-139.md`). Present iff the
job carried a transform and the outcome is `ok`. It is what one run of
the transform over this observer produced: its claims and what goes with
them, or the record that the run failed.

```
Edits := scheme:    uv               1
         transform: digest           the request id (§3)
         failure:   opt<Failure>     §4.6: the run failed. Then every list below except `files` is empty
         files:     list<FileRef>    the files this section names; sorted by path, no two equal
         subjects:  list<Subject>    §4.1; sorted by `id`, no two equal
         links:     list<Link>       §4.1; sorted by (a, b), no two equal
         claims:    list<Claim>      §4.2; sorted as there, no two equal in the sort key
         groups:    list<list<uv>>   §4.4
         reports:   list<Report>     §4.5
         changed:   list<Changed>    §4.5
         renamed:   list<Rule>       §4.5
         instances: list<Instance>   §4.5
```

Every entry of `files` is also in the shard's `inputs` with the same size
and content, or is the main file. A **place** is a range of one of them:

```
Place := file: uv, lo: uv, hi: uv        `file` an index into `files`; lo <= hi <= the file's size
```

The counters of a run (`api.md` §7.6 rule 6, and §6.3 below) are in the
shard's `counters`, not in this section.

### 4.1 Subjects

An observer may list the entities the transform is about, as far as it
can see them. The native rename does; a programmable transform has no
operation that makes one (§4.8).

```
Subject := id:      KeyId            the entity's key id in this observer, with no rules (digest.md §3)
           rule:    opt<Rule>        the rule that undoes what the transform does to the entity's key
                                     (verify.md §2.1); absent if its key does not change
           role:    Role
           of:      list<KeyId>      for a follower: the entities it follows; sorted, not empty. Else empty
           flags:   uv               SubjectFlags
           display: str              the entity as a person would write it; for reports only

Role := seed = 0          the request names it (§9.1)
      | candidate = 1     it must change if an entity it is linked to does (§9.2)
      | follower = 2      its key changes because of the entities in `of` (§9.2)

SubjectFlags := bit 0  read_only      some declaration of the entity is in a read-only file
                bit 1  unsupported    the transform cannot change an entity of this kind (§9.5)
                bit 2  name_taken     the scope already declares the new name (§9.5)
                bit 3  unreachable    the entity is referenced where the transform cannot find the name (§9.5)
```

```
Link := a: KeyId, b: KeyId           a < b; both are subjects of this shard
```

A link says the two entities change together or not at all. A subject's
`rule` is in force only if reduce **selects** the subject (§5.2); that is
how a rule differs from an entry of `renamed` (§4.5), which is in force
whatever else happens.

The producer gets `id` and `rule` from `slip_digest::query::Keys`
(`verify.md` §9.5): they are the key the walk gives the entity and the
rule the walk will match, not a second computation of either.

Whether a subject has a `rule`, and which, is a function of its key and
the request, never of what else the observer saw: two observers that
give one id give it the same rule or both none (reduce §5.2 rule 1 holds
them to it). Where an observer shows something that makes the rule
unsafe to use (a key that follows a pattern member, §9.5), the subject
keeps its rule and carries a flag instead.

### 4.2 Claims

```
Claim := file:     uv                index into `files`
         lo:       uv
         hi:       uv                lo <= hi <= the file's size
         stance:   Stance
         pieces:   list<Piece>       the replacement; empty unless stance = replace
         subjects: list<KeyId>       the subjects the bytes denote here; sorted, no two equal
         reason:   Reason            `none` unless stance = refuse, or `outcome_only` when stance = unresolved
         tiers:    uv                bit t set: the claim was derived at tier t (t = 0, 1, 2, 3; bit 4: X)
         macro:    opt<MacroSite>    absent if `tiers` is bit 0 alone
         votes:    uv                times this observer derived the claim; at least 1
         notes:    list<bytes>       shown beside the edit in reports; sorted, no two equal

Stance := replace = 0        these bytes become the text of `pieces`
        | keep = 1           these bytes denote something the transform must not change
        | refuse = 2         these bytes would have to change and cannot
        | unresolved = 3     these bytes may denote a subject; this observer cannot tell

Piece := literal = 0: bytes                         not empty
       | copy    = 1: Place                         lo < hi
       | spelled = 2: (key: KeyId, text: bytes)     `text` not empty
       | identifier = 3: (text: bytes, key: opt<KeyId>)
                                                    `text` one plain identifier (WP-132)
       | dependent  = 4: (text: bytes, was: bytes)  `text` and `was` plain identifiers, `text != was` (WP-154)

Reason := none = 0 | macro_body = 1 | pasted = 2 | crossing = 3 | not_a_file = 4 | not_owned = 5
        | file_recoded = 6 | not_plain = 7 | mixed_set = 8 | mixed_instances = 9
        | directive = 10 | instantiated = 11 | captured_at_instance = 14
        | unsupported_role = 15 | outcome_only = 16
        | include_split = 24 | nested_opening = 25 | unkeyed_unit = 26
        | inline_mismatch = 27 | to_ambiguous = 28
        | stay_not_honoured = 31
        | route_unseen = 40 | found_split = 41 | view_split = 42 | tag_declares = 43
        | spell_rejected = 44 | inline_view = 45 | unnamed_view = 46 | shadow_declined = 47
        | comment_in_name = 48 | directive_visibility_unknown = 49
        | declarator_placement_unknown = 50 | uses_disagree = 51 | linkage_identity = 52
          13 is reserved (rebuilt, WP-118 to WP-1021), never reused
          29 is reserved (inline_unknown, WP-193 K1 to WP-298), never reused
          30 is reserved (content_key_split, WP-232 fix rounds 1-2), never reused

MacroSite := name_start: uv          offset, in the claim's file, of the name token of the outermost
                                      macro invocation the bytes are an argument of or were produced by
             name:       bytes       that macro's name
```

`mixed_set`, `mixed_instances` and `instantiated` are the rename's
reasons of §9.2 and §9.4: what a name names is mixed, over the set found
at the definition or over the instantiations the observer made; or
(since `docs/wp/WP-139.md`, item 8) every instantiation binds the name
to a subject and the request asked for the refusing form (`dependent:
refuse`, §3), where WP-127 said `mixed_instances` of one instance and
one subject. `instantiated` was added without a change of format
version, as a new enumeration value is (`model.md` §2). (WP-139's fix
round added `no_holder` = 12; its second review removed it before any
release, with the exemption it guarded: 12 is unlisted, and stays so.)
`captured_at_instance` = 14
(WP-152): a dependent name edited on instances (§9.4) would be captured
in an instantiation by a non-subject declaration named like the new
name. `unsupported_role` = 15 (WP-149): a written reference to a subject
in a syntactic role that §9.3's role × target kind table does not serve
for that target kind, accompanied by a `note` report at the claim's
place naming the role. `outcome_only` = 16 (WP-154): a dependent name
whose pre-image rows all bind a subject, at least one of which has no
witness in a matched unit, so the rename leaves it `unresolved` rather
than editing it. Unlike every other non-`none` reason, `outcome_only` is
allowed only on a claim of stance `unresolved` and is refused on
`refuse` (and in `EditSet` refusals). `include_split` = 24 (WP-193): a
namespace block or included header split across `#include` boundaries or
read under disagreeing views (`09-namespace-migration.md` §5.3).
`nested_opening` = 25 (WP-193): a multi-component `--to` tail cannot be
written onto an `inline` or attributed namespace opening (`inline
namespace a::b` and `namespace [[attr]] a::b` are ill-formed in C++).
`unkeyed_unit` = 26 (WP-193 / WP-175 FR10): a namespace opening holds a
unit under `from` with no unit key (`09-namespace-migration.md` §5.3).
`inline_mismatch` = 27 (WP-193 fix round 2): the root opening being renamed
and a declaration of the destination namespace that some observer sees
disagree on `inline` (§5.3 of `09`, the root form); from WP-193 fix round 3
also an opening written without `inline` of an inline root, and from fix
round 4 an opening written `inline` of a root that has a declaration not
written `inline` (`migrate.md` §9). `to_ambiguous` = 28 (WP-193 fix round 4):
renaming the opening declares a prefix of the destination in a scope where
its name would also be found as another declaration, or would hide one
(`migrate.md` §4.6); from WP-193 package K1 also any declaration, dependent
name or macro definition bearing a component the rename writes.
29 (`inline_unknown`) is retired and reserved: from WP-193 package K1 to
WP-298 it refused an opening of an inline namespace being renamed that is not
its first declaration, because no Kiln record told whether it is written
`inline` (cause `kiln/written-inline`); Kiln WP-3850 records it per opening
(`Ast::written_inline`), so from WP-298 such an opening written without
`inline` refuses `inline_mismatch` as in fix rounds 3 to 9, one written
`inline` does not refuse, and a reader rejects reason 29 as a bad reason, as
it does 30. 30 (`content_key_split`) is retired and
reserved: WP-232's fix rounds 1 and 2 refused a content-key collision with it;
design 232r §5.5 made every such collision an error of the fold, and since
WP-1074 each copy goes with its place (`migrate.md` §2.2), so it is no longer
emitted, and the number is not reused. A reader rejects reason 30 as a bad reason (the shard is
malformed), as it does any unlisted reason. `stay_not_honoured` = 31 (WP-252):
a root opening the plan would rename holds a stayer that no stayer run covers,
so renaming it would move what must stay (rule H-F, `migrate.md` §4.4); the
fold refuses the root with its subtree movers as the pins. (Design 195-Ka
named 30, which is reserved.) From package K1 `inline_mismatch` compares entity
flags only (from WP-298 also Kiln's per-opening written-`inline` record), and `nested_opening` is no longer produced (a `--to` tail of more
than one component is refused at the rule, `to_tail`). All were added without
a change of shard format version, as `instantiated` and
`captured_at_instance` were. 40 to 47 are the requalifier's (WP-249, design
195-K K2; `migrate.md` §11.9): `route_unseen`, `found_split`, `view_split`
(P0's outcomes that propose no spelling), `tag_declares` (a declaring
elaborated-type-specifier is never qualified), `spell_rejected` (the
spelling is not admitted, §11.5), `inline_view` and `unnamed_view` (R4: the
target's path holds an inline namespace the name did not write, or an
unnamed one) and `shadow_declined` (a name trusted through a
using-declaration whose own claim the plan declines). 48, `comment_in_name`
(WP-249; WP-904), refuses a name that holds more than a `::` and white space
between its recorded tokens (the respelling would drop a comment). White
space alone is no refusal: the replacement keeps it at its `::`, so
the tokens from the last name on keep their lines (`migrate.md` §11.5).
32 to 39 are left to WP-194's wraps. Added without a change of shard format
version. Code 49, `directive_visibility_unknown`, is WP-319's refusal
at a using-directive whose observer facts do not establish the prior openings
needed to choose an image (`migrate.md` §2.2 U1).
Code 50, `declarator_placement_unknown`, refuses a new leading
`::` on a function or variable declarator without an exact-site
placement certificate (WP-323 for a moving one, WP-252 for a retained one
or a head site, `migrate.md` §11.5).
Code 51, `uses_disagree`, refuses a name written in a macro argument
whose landings in one observer need different text: one is never edited
(a local, an operator, an argument-dependent call, a declaring tag) while
another edits, or their rooted spellings differ (WP-366,
`landed/migrate/WP-366.md` §3). A reading of the same bytes as plain code
in that observer is a landing too, and a name in a file read twice as code
whose two readings need different text is refused the same way (WP-375,
`migrate.md` §11.8).
Code 52, `linkage_identity`, refuses when an external-linkage mangled
declaration that stays because its definition is absent from the closed
world (`S2:declared_only`) has its Kiln declaration identity changed by
moving entities; its pins are the moving entities responsible so the
post-image continues to link against the unseen provider. How they are found is
[WP-1004](landed/migrate/WP-1004.md).
These pins are a real limit, not a gap (WP-264): a type that enters the mangled name of a
declaration whose provider is outside the observed world stays; the remedy is to observe the
provider's translation units or to make the declaring header read-only, not a Slip change.
A `slip migrate run` with `--outcome-digest only` does not refuse here. It publishes the image,
whose units may then not link against a provider outside the database
([WP-1018](landed/migrate/WP-1018.md) §1).

**Pieces** are those of `api.md` §7.1, and mean what it says:

| Piece | Means |
|---|---|
| literal | its bytes |
| copy | the text of the range in the result of the run: its bytes with every accepted edit that lies properly inside the range applied (§5.4, §7.1). Copy is by reference, not by value |
| spelled | `text`, written as a name that is meant to denote the entity `key`. Verification checks that it does (`verify.md` §10); nothing else in this file reads `key` |
| identifier | `text`, written as a name (`api.md` §7.1 rule 7). Without `key` it claims nothing about what the name denotes; with `key` it means what a spelled piece means and is checked as one (`api.md` §7.2 rule 6) |
| dependent | `text`, written as a dependent name that was spelled `was` (WP-154). Carries no key and produces no spelled-entity obligation; reduce derives a `Declared.tokens` entry from each landing of the piece (§6.2) |

An identifier piece's `text` is not empty and is one *plain* identifier
(`api.md` §6.1 rule 1: ASCII letters, digits and `_`, not starting with a
digit, not a keyword or an alternative token); a reader refuses one that
is not as Malformed (§4.7). Its JSON form is `{"identifier": bytes}`, with
a second member `"key": id` after it only when the key is present.
A dependent piece's `text` and `was` are both plain identifiers and must
differ (`text != was`); its JSON form is `{"dependent": {"text": bytes,
"was": bytes}}`.
Identifier pieces (WP-132) and dependent pieces (WP-154) were each added
without a change of format version (the scheme stays 1, the shard's
version stays): a reader of before them refuses an unlisted tag as
Malformed (`spec/model.md` §2), rather than misreading it. The refusal
of an unlisted tag is shown by `crates/slip_model/tests/edits.rs`
`identifier_piece_unlisted_tag_is_refused`.

No two literal pieces are adjacent. A `replace` with no piece deletes the
bytes. A `KeyId` in a piece is in the key space of the pre-image
(`verify.md` §2).

The **site** of a claim is `(file path, lo, hi)`. Claims are sorted by
`(file, lo, hi, stance, pieces)`: `pieces` as a sequence, a piece by its
tag and then its fields, bytes and ids by their bytes. Two claims equal
in that key are one claim (§4.3). A `replace` claim is an **edit**, and
its identity is `(file path, lo, hi, pieces)`, with the file of a copy
piece taken as its path: this is the edit of `api.md` §7.6.

- A `replace` claim has `lo < hi`, tiers 0, 1 and 2 only (tier 2 for
  owned macro-body votes per `09-namespace-migration.md` §9.2–§9.3), and
  is in an owned file. Its `pieces` may be empty.
- **Insertion claims** (WP-174; `docs/design/09-namespace-migration.md`
  §5.4) insert text at a file byte offset (`lo = hi = at`) without
  replacing bytes, at tier 0 in an owned file. They are carried in
  optional critical shard section **38 (`insertions`)** alongside
  section 32 (`edits`), omitted when empty so shards without insertions
  keep their exact bytes and content ids (`spec/model.md` §2, §8):

```
Insertions   := claims: list<InsertClaim>
                groups: list<list<GroupMember>>    atomic groups with >= 1 insertion (§4.4)

InsertClaim  := file:     uv                       index into `edits.files`
                at:       uv                       file byte offset (at <= file.size)
                side:     Side
                rank:     uv                       u32: order at one (file, at, side)
                stance:   InsertStance
                token:    opt<TokenRange>          bound token in `file`; present iff stance = insert
                pieces:   list<Piece>              non-empty for insert; empty for other stances
                subjects: list<KeyId>              sorted, no two equal; non-empty for insert
                reason:   Reason                   `none` unless stance = refuse
                tiers:    uv                       tier 0 alone (1) unless stance = refuse
                macro:    opt<MacroSite>           absent if `tiers` is bit 0 alone
                votes:    uv                       at least 1
                notes:    list<bytes>              sorted, no two equal

Side         := after = 0 | before = 1
InsertStance := insert = 0 | keep = 1 | refuse = 2 | unresolved = 3
TokenRange   := lo: uv, hi: uv                     lo < hi <= file.size; before => at <= lo, after => hi <= at
GroupMember  := replace = 0: uv                    index into `edits.claims` (a `replace` claim)
              | insert  = 1: uv                    index into `insertions.claims` (an `insert` claim)
```

  An insertion's **site key** is `(file path, at, side, rank)`. Insertion
  claims are sorted by `(file, at, side, rank, stance, token, pieces)`;
  equal derivations join as in §4.3. An `insert` claim's identity across
  shards is `(file path, at, side, rank, token, pieces)` under its own
  domain tag (`slip.reduce.insert.v1`), leaving `replace` edit identities
  unchanged. Map-side rule (checked by `slip_apply` / `slip check` where
  source bytes are read): the **gap** between `at` and the bound token
  (`[at, token.lo)` for `before`, `[token.hi, at)` for `after`) is white
  space only: spaces, tabs, form feeds, vertical tabs, line endings, line
  splices, whole comments and the other white space clang skips between
  tokens: a NUL, a BOM at the start of the file, and Unicode white space
  (clang 19's set: U+0085, U+00A0, U+1680, U+180E, U+2000 to U+200A,
  U+2028, U+2029, U+202F, U+205F and U+3000), in UTF-8 or as a universal
  character name (`\u00A0`, `\U000000A0`, `\u{A0}`, `\N{NO-BREAK
  SPACE}`). A `#` behind such white space at a line start begins a
  directive; Unicode white space ends an identifier and a pp-number; and
  an offset before the end of a BOM at the file's start is inside a
  token (text there would move the BOM off the start, where clang
  rejects it) (fix round 10). `at` never lies between the `\r` and the
  `\n` of a `\r\n` line ending, in code or in a directive: text
  written there splits the line ending in two (fix round 12, SF-l1).
  No token or literal lies in it; neither
  end of it, and neither end of the bound token, lies inside a comment,
  a literal or a token; and no preprocessing directive lies in it or
  strictly contains `at`, other than, for an `after` insertion, the bound
  token's own directive when `at` lies after that directive's end and,
  under every reading of the directive (with and without header names,
  raw strings and digit separators, below), only white space, comments
  and splices
  follow the bound token in it (`// c` in `#include <a.h> // c`; fix
  round 11). Tokens are read as the lexer reads them:
  punctuators maximally (`<<=`, `->*`, `...`, `%:%:`, with `<::` read
  as `<` then `::` unless `:` or `>` follows), identifiers with their
  universal character names, a string or character literal with its
  encoding prefix (`L`, `u`, `U`, `u8`, and the raw prefixes) and its
  ud-suffix (`"ab"_s`), a pp-number through universal character names,
  all through line splices and under both trigraph readings, both
  raw-string readings and both digit-separator readings. Apply does not
  know the dialect a file is compiled in. Raw strings are read in
  gnu99 and later GNU C and in C++11 and later, and not in ISO C or
  C++03: there `R"(` is the identifier `R` and an ordinary string, and
  a `"` inside the raw string's body ends it. Digit separators are read
  in C++14 and later and in C23, and not in C++11 or C before C23:
  there `1'0 '` is the pp-number `1` and the character literal `'0 '`.
  Each pair is a reading of its own, as trigraphs are, and a failure
  under any combination of readings refuses the set, in code and in
  directives alike (fix round 12, WA-l2 and WA-l3). Line
  splices are read as clang reads them: `\` or
  `??/`, then `[ \t\f\v]*`, then `\n`, `\r\n`, `\n\r` or a lone `\r`.
  Kiln and GCC end a splice at the `\n` of `\n\r` and read the `\r` as a
  line ending of its own; that narrow reading is checked too, and a
  failure under either reading refuses the set. That holds for the rule
  on directives too: a directive either reading finds in the gap, or
  around `at`, refuses the set. Clang can see a directive the narrow
  reading does not (`*\`, `\n\r`, `/` closes a comment for clang only),
  and the narrow reading, Kiln's, one clang does not (after a `\r` that
  ends a splice's line) (fix round 9 of `spec/landed/edits/WP-174.md`).
  Clang's reading also takes NULs in the splice white space of a block
  comment's closer (`*\`, NUL, `\n`, `/` closes it, as clang's
  `isEndOfBlockCommentWithEscapedNewLine` reads it); Kiln's does not, so
  a file holding a NUL is read under both readings too (fix round 10).
  The narrow reading is Kiln's, not GCC's in every case: GCC also
  splices `\`, NUL, newline (`#define X 1 \`, a NUL, then `+ 2` on the
  next line is `1 + 2` to g++), which neither reading does. That needs
  a NUL in a source file and is out of scope (fix round 11, SF-k3).
  C89 and C90 are out of scope too: there `//` does not begin a comment
  (`a //* c */ b` is `a / b`), and apply always reads it as one (fix
  round 12, SF-l2).
  A raw string's delimiter is at most 16 characters of `!` to `~` other
  than `(`, `)` and `\`, as clang reads it; with no `(` after it, clang
  reads one token from the delimiter to the next `"` (or the file's
  end), and so does apply. A word that is an encoding or raw prefix
  right before a quote, after a literal, begins a new literal, not a
  ud-suffix (`"a"R"(b)"` is two literals) (fix round 11).
  One cut inside a punctuator is allowed here: right
  after one of its leading `>`s, where Kiln splits a `>>`, `>=` or `>>=`
  that closes a template argument list into two tokens (apply does not
  parse, so it takes such a cut for that split). A run of insertions
  written there is refused by the post-image's check while the
  post-image still holds that punctuator (§7.1, *Context*). A
  directive is a logical line whose first token is `#`, `%:` or `??=`
  (trigraphs on), or an `import`, `export import`, `module` or
  `export module` line ([cpp.pre]). Clang 19 with C++20 modules also
  reads a header name after an `import` that is not at a line start
  (after `;` or `}` on the line, with the `<` on a later line, or from
  a macro): its import sequence (`Preprocessor.cpp`,
  `LexAfterModuleImport`). Apply does not; **guard G1** stands in for
  it until apply stops lexing
  (`docs/design/10-insertion-lexical-obligations.md` §3; WP-174 I0).
  An edit set with at least one `insert` edit is refused, with
  `header_units` (§6), before apply builds anything, when any observer
  of the plan, selected or not, has a command-line argument that can
  make a header unit or a module map known to clang: an argument that
  starts with `-fmodule` (`-fmodules`, `-fmodules-ts`, `-fmodule-file`,
  `-fmodule-map-file`, `-fmodule-header`, `-fmodule-name`, and
  `-fmodules-cache-path` too), `-fimplicit-module`,
  `-fprebuilt-module`, `-fprebuilt-implicit-modules`,
  `-fbuiltin-module-map` or `-fcxx-modules`; or is `-Xclang` (or
  `-Xclang=…`), `-cc1` or `-include-pch`; or is an unexpanded `@file` (anywhere, `argv[0]`
  included); or starts with `--config` (`--config`, `--config=`,
  `--config-user-dir=`, `--config-system-dir=`: a file of arguments,
  or a directory clang reads one from); or `-x` (joined or separate, or its
  alias `--language`) with a language that starts with `c++-module` or
  `c++-header-unit`, or `c++-user-header` or `c++-system-header`; or
  `/headerUnit…` or `/translateInclude…` (any case, with `/` or `-`);
  any of these as a piece of `-Wp,` or after clang-cl's `/clang:`; or
  whose main file (its real path,
  or an input as spelled: an argument after `argv[0]` not starting
  with `-`) ends in `.cppm`, `.ccm`, `.cxxm`, `.c++m` or `.ixx` (any
  case). Why it is sound: after such an `import`, clang compiles the
  translation unit only if a module is known for the header (else
  "file not found", `err_header_import_not_header_unit`, or a
  `header_name` the parser rejects outside an import declaration), and
  of the ways a module becomes known to clang 19, those arguments are
  the only ones a plan records in full. Three ways are not covered, and
  each is safe today for a reason outside G1:
  - an implicit PCH: the first `-include <h>` (or `--include`) with
    `<h>.pch`, or a `<h>.gch` holding a PCH, next to `<h>`, which clang
    loads as `-include-pch`. The `-include` is in the plan, the file
    next to it is not. Kiln's driver makes the same probe and rejects
    the observer (`drv_front_end_unsupported`), so it is unparsed and
    the run `incomplete` unless `--allow-unparsed`;
  - default configuration files (`clang++.cfg`, `<triple>-clang++.cfg`,
    … in the compiler's directory or the configuration directories
    clang was built with);
  - the environment: `CCC_OVERRIDE_OPTIONS` edits the command line;
    `CL` and `_CL_` do so for clang-cl only, which never reaches G1
    (`unsupported_compiler`).

  No plan records the last two, and Kiln reads neither: it parses the
  observer without the module, and a translation unit whose `import`
  needs a module does not compile without one, so Kiln reports errors
  (a `diagnosed` shard) and the observer is unparsed, as for the PCH.
  This holds for a selected observer; one that is not selected is never
  parsed, and the run is `partial`, acted on only with `--allow-partial`
  (§8.5). With `--allow-unparsed` (or `--allow-partial`, for an observer
  that is not selected), none of the three is guarded. `reduce` refuses the
  set (`slip_reduce::reduce_guarded`); `check` refuses a set given whole
  that G1 would refuse, as an input error (§10.2). G1 leaves with
  apply's lexing, not before. A directive ends before its line's line
  ending, `\n`, `\r\n` or a lone `\r` (fix round 13: a lone `\r` ends a
  line for clang and Kiln), and that end is found with the readers used
  for the rest of the file: a line ending inside a comment, a literal
  (raw strings with every prefix, under the reading that has them) or a
  token does not end it. A directive is read in its reading's dialect
  throughout, as the code around it is. Within one reading, clang may
  still read a directive more than one way, by context apply does not
  know, and the ways may end it apart. Apply follows each way as a
  reading of the rest of the file of its own: it reads the file as a set
  of states, a state being a position at which it reads code and whether
  a line starts there. A directive forks the state, one per end of its
  ways, and states alike are one, so they rejoin (in real code at the
  next line ending outside a comment or literal). An offset is taken
  only where every state reads it as code, at the same boundary and
  outside every directive any of them reads: a failure under any state
  refuses the set. One end for all is not conservative, the latest
  either: clang reads the bytes between its own end and a later one as
  code, where a comment or literal it opens can run past the later end
  (fix round 13, WA-m1, which round 12's latest end missed). The ways
  are:
  - a `<` with a later `>` on its logical line is a header name to that
    `>` or a punctuator. A header name (`<a'b.h>` is one token) is read
    by clang after `#include`, `#include_next`, `#import`, `#embed`,
    `#__include_macros`, `import` and `export import`, after
    `__has_include`, `__has_include_next` and `__has_embed` or their `(`
    in `#if` and `#elif`, after `#pragma GCC dependency`, and as either
    argument of `#pragma include_alias` (fix round 11). Those names can
    come from a macro (`#define HI __has_include` and `#if
    HI(<a'b.h>)`, or `#include E <a'b.h>` with an `E` that expands to
    nothing), and apply does not expand macros, so it reads every such
    `<` both ways (fix round 12, WA-l1), except in a `#define`, whose
    body clang lexes as tokens, never with a header name (fix round 13);
  - the rest of an `#error`, `#warning` or `#pragma mark` line, after
    its name (and `mark`), is read by clang raw to its line ending in a
    group it takes (no comments and no literals: `#warning it's` is one
    line, and `#warning w /* x` opens no comment), and as tokens in a
    skipped group. Apply reads it both ways (fix round 13, WA-m2).

  More than 16 states at once is not code apply is made for: every
  offset from the earliest of them to the latest, once they are 16 or
  fewer again, is refused, and past 64 the rest of the file is refused
  and apply reads no further (fix round 13). A `<=>` with a `=` right
  after it is read as one token with that `=` too: before C++20 it is
  `<=` and `>=`, so no offset between the `<=>` and the `=` is taken
  (fix round 13, Q4). An `after` insertion bound to a
An `after` insertion bound to a
  directive's last token (the closing `>` of an `#include <…>` wrapped
  as a unit, `docs/design/09-namespace-migration.md` §5.3) cannot have
  `at` at that line's end: the run would be written inside the
  directive, and apply refuses it (§7.1, *Context*). Producers bind such
  an insertion at the next line's start, `at` just after the line
  ending, with the line ending and any white space and comments after
  the token (`#include <a.h> // c`) in its gap. Pure `replace` groups
  stay in `edits.groups`; groups containing at least one insertion are in
  `insertions.groups`.
- `keep` claims have tiers 0, 1 and 2 only (tier 2 for owned macro-body
  votes per `09` §9.2–§9.3); `unresolved` claims have tiers 0 and 1 only;
  their range is a token's file range (§2.3).
- A `refuse` claim's range is where a person must look: for `macro_body`
  the token's bytes in the macro definition (but a block refusal of
  `migrate`, which the fold records on the block's root opening, is at the
  opening's first token, or at the outermost invocation when a macro writes
  that token: `namespace NSNAME {` with `#define NSNAME legacy` refuses at
  `namespace`; `spec/migrate.md` §4.4, `09` §11.2); for `not_owned`
  and `not_plain` the range Kiln gave for the name (§2.2), in whatever file
  it is; for every other reason the name token of the outermost
  invocation, or `[0, 0)` of the main file if there is none. It is also
  `[0, 0)` of the main file when that place is in a buffer that is not
  a file, or in a file whose load report is not clean (§2.3
  `file_recoded`): offsets there are not offsets of a file's bytes.
  `subjects` is not empty.
- `macro` is absent when the bytes are not from an expansion (tier 0),
  and when the outermost invocation's name token is not in the claim's
  file (a `macro_body` refusal whose range is in a header and whose
  invocation is elsewhere; a claim at `[0, 0)` of the main file because
  the invocation is in no file): `name_start` is an offset in the
  claim's file.
- `keep` is claimed for every name token whose bytes equal those a
  `replace` of the transform would replace elsewhere and that this
  observer resolved to an entity that is not a subject (rename: every
  name spelled like the old name that denotes something else). `subjects`
  is then empty.
- `subjects` names subjects of the shard, of any role. A claim of a
  producer without subjects has none.
- `notes` and `subjects` are no part of a claim's identity.

Only the native rename makes `keep`, `refuse` and `unresolved` claims. A
programmable transform has no operation for them; what it does not
request, it is silent about (`api.md` §7.3 rule 7).

### 4.3 Votes

One range of file bytes can be seen by the parser several times in one
observer: an argument substituted twice, a header included twice. Each
time is one derivation. Derivations that agree in the sort key are one
claim, with `votes` their number, `tiers` the union, `macro` the least
`MacroSite` (by `name_start`, then `name`), `reason` the least number
other than `none`, and `subjects` and `notes` the unions. Derivations
that disagree are several claims at one site, and reduce sees the
disagreement. A producer that does not count derivations writes 1.

### 4.4 Groups

```
groups: list<list<uv>>     each a strictly ascending list of two or more indices of `replace` claims;
                           the lists sorted as sequences; no index in two lists
```

The members of a list are applied all or none (`api.md` §7.3 rule 4). A
group's identity is the set of its members' identities, so it does not
depend on the indices. Groups of one run that share a member are one
group, and a group of one member is no group (`api.md` §7.6 rule 2): a
producer writes neither. Under an `indivisible` request the whole run is
one group whatever this list says, and the native rename writes none.

### 4.5 Reports and declarations

```
Report := place:    opt<Place>       absent: the subject unit as a whole
          severity: Severity
          message:  bytes
          attached: bool             the place is the nearest the producer could name, not the place
                                     meant (api.md §7.4 rule 3)

Severity := note = 0 | review = 1 | error = 2

Changed := key:    KeyId             a unit whose digest is meant to differ
          place:  Place             lo < hi: the bytes whose edit is the reason
          reason: bytes

Instance := place:    Place          lo < hi: a dependent name's token in the pattern, the place of a claim
            spec:     opt<KeyId>     the specialisation whose instantiation bound the name; absent if it has no key
            display:  str            the specialisation as a person would write it; for reports only
            subjects: list<KeyId>    the subjects the name denotes there; sorted, no two equal; empty: a
                                     declaration that is no subject
```

A note, a report's message and a declaration's reason are `bytes`, not
`str`: a programmable transform makes them from character arrays, and
`api.md` §7 does not require them to be UTF-8. They are compared and
sorted as bytes, and nothing of a run output is lost or refused for its
encoding. They are text only where they are printed (§10.5). A failed
run's texts (§4.6) are `str`: the host and Kiln's renderer make them.

- `reports` is sorted by `(place, severity, message, attached)`, an
  absent place first, and has no two equal entries.
- `changed` is sorted by `(key, place, reason)` and has no two equal
  entries. An entry is **in force** only if reduce accepts an edit that
  shares a byte with its place (§6.2; `api.md` §7.5 rule 7). There is no
  entry without a place.
- `renamed` is a rule table (`verify.md` §2): sorted by
  `(parent, kind, name, disc)`, no two entries with the same. Its rules
  are in force whether or not any edit is accepted. A rule cannot make
  two different programs compare equal (`verify.md` §2.1), so a rule
  whose edits were rejected costs a reported difference and nothing
  else.

- `instances` (`docs/wp/WP-139.md`) is the evidence of a rename's row-2
  claims (§9.4): one entry per claim at a dependent name that is not
  `unresolved` and per specialisation the observer made that is
  evidence there. It is sorted by `(place, spec, display, subjects)`, an
  absent `spec` first, and has no two equal entries. Its place is that of
  a claim of the section (the rename writes it so; the format does not
  check it, and reduce keeps an instance only at an accepted edit or a
  refused site, §6). A programmable transform makes none (§4.8).
  It says nothing to reduce's outcome of a site: reduce carries it to the
  edit set (§6) for the report (§10.5) and for what a refusal was made
  on.

A report of severity `error` says the transform could not do its job in
this observer. §8.5 says what it does to the result.

### 4.6 A failed run

A run of a programmable transform can fail (`api.md` §2.8). The shard's
outcome is still `ok`: the observer parsed, and its `digests` are those
of any map shard. `failure` records the run:

```
Failure := kind:     FailureKind
           message:  str                  the cause, for a person (below); no place or path in it
           place:    opt<SourcePlace>     where in the transform's source it arose (below)
           rendered: str                  the diagnostics as Kiln renders them, the call stack included
           refusal:  opt<HostRefusal>     for `uncaught` with a `slip::error`

FailureKind := uncaught = 0 | not_constant = 1 | step_budget = 2 | memory_budget = 3
             | depth_limit = 4 | host_failure = 5

SourcePlace := file: path, line: uv, column: uv
HostRefusal := function: str, errc: str, message: str, subject: opt<Place>
```

`message` is the cause of the failure, taken from Kiln's structured
diagnostics, never cut out of the rendered text: for an `uncaught`
`slip::error` (or class derived from it) with a refusal, the refusal
("an uncaught slip::error: <message> (<errc>)", `api.md` §2.8 rule 3);
when the run's first error is Kiln's "call to consteval function
'transform' is not a constant expression", that error's first note of
free text (the evaluator's account of what went wrong: "dereferencing a
null pointer is not allowed …", "unhandled exception of type 'mine' …",
the budget reached); otherwise the first error's own message (a limit of
Kiln's reached in an instantiation made at run time); for
`host_failure`, what failed in the host. `place` is the place of that
cause in the transform's source, as Kiln names the file (the path as
given, never made absolute by Slip), the physical line and the column
(from 1, in bytes); when the cause lies in a header of the resource
directory (`<slip/meta.h>` throws every `slip::error`), the first frame
of the call stack outside them, else the first error's own place. The
place in the *subject* that a refused value denotes is
`refusal.subject`, never `place`.

`errc` is the enumerator's name (`api.md` §4). A failed run hands over
nothing else (`api.md` §7.6 rule 5): `subjects`, `links`, `claims`,
`groups`, `reports`, `changed` and `renamed` are empty, and `files` holds
at most the file of `refusal.subject`. An observer whose run failed was
not examined by the transform; it is still verified like every other
(§8.2). The native rename does not fail this way: an error in it fails
the job.

### 4.7 Invariants

| Rule | Offset | JSON path |
|---|---|---|
| `scheme` is 1 | the field | `sections.edits.scheme` |
| with a `failure`: the nine lists are empty and `files` has at most one entry | the first byte of the first list that is not, in field order | that list |
| with a `failure`: `refusal.subject`, if present, is within its file (`file` an index of `files`, `lo <= hi <= size`); `files` is empty unless `refusal.subject` is present | the `subject` field's opt tag; the `files` count | `sections.edits.failure.refusal.subject`; `sections.edits.files` |
| `files` strictly ascending by path | that `FileRef`'s first byte | `sections.edits.files[i]` |
| `subjects` strictly ascending by `id` | that subject's first byte | `sections.edits.subjects[i]` |
| `of` not empty iff role is `follower`; strictly ascending | the `of` field | `sections.edits.subjects[i].of` |
| flag bits above 3 are 0 | the `flags` field | `sections.edits.subjects[i].flags` |
| `links` strictly ascending; `a < b` | that link's first byte | `sections.edits.links[i]` |
| a claim's `file` is an index of `files`; `lo <= hi <= size`; `lo < hi` for `replace` | the claim's first byte | `sections.edits.claims[i]` |
| `pieces` empty unless `replace`; no empty literal or spelled text; an identifier piece's `text` one plain identifier; a dependent piece's `text` and `was` plain identifiers with `text != was`; no two literals adjacent; a copy's place is within its file and not empty | that piece's first byte, or the `pieces` field | `sections.edits.claims[i].pieces[j]` |
| `reason` is `none` for `replace` and `keep`; `none` or `outcome_only` for `unresolved`; not `none` and not `outcome_only` for `refuse` | the `reason` field | `sections.edits.claims[i].reason` |
| `subjects` and `notes` strictly ascending | the field | `sections.edits.claims[i].subjects`, `sections.edits.claims[i].notes` |
| `tiers` not 0, bits above 4 are 0, bit 2 (tier 2) only for `replace`, `keep` or `refuse` (`09` §9.2–§9.3 owned macro-body votes), bits 3 and 4 only for `refuse`; `macro` absent if `tiers` is 1 | the `tiers` field | `sections.edits.claims[i].tiers` |
| `votes` at least 1 | the `votes` field | `sections.edits.claims[i].votes` |
| `claims` strictly ascending in the sort key | that claim's first byte | `sections.edits.claims[i]` |
| a group has two or more members, strictly ascending, each the index of a `replace` claim; no index in two groups; `groups` strictly ascending | that group's first byte | `sections.edits.groups[i]` |
| `reports` strictly ascending; a place within its file; `severity` at most 2 | that report's first byte | `sections.edits.reports[i]` |
| `changed` strictly ascending; a place within its file and not empty | that entry's first byte | `sections.edits.changed[i]` |
| `renamed` strictly ascending by the bytes of the encoded `(parent, kind, name, disc)` | that rule's first byte | `sections.edits.renamed[i]` |
| `instances` strictly ascending; a place within its file and not empty | that instance's first byte | `sections.edits.instances[i]` |
| an instance's `subjects` strictly ascending | the `subjects` field | `sections.edits.instances[i].subjects` |
| `insertions` (section 38): only with `edits` (section 32), not empty, `failure` absent | the section's first byte | `sections.insertions` |
| an insertion claim's `file` is an index of `edits.files`; `at <= size`; `rank <= u32::MAX` | the claim's first byte (or `rank`) | `sections.insertions.claims[i]` |
| `token` present iff `stance = insert`; `lo < hi <= size`; `before => at <= lo`; `after => hi <= at` | the `token` field | `sections.insertions.claims[i].token` |
| `pieces` non-empty for `insert`, empty otherwise; piece rules as above | the `pieces` field or piece | `sections.insertions.claims[i].pieces[j]` |
| `reason` is `none` iff `stance != refuse`; `subjects` non-empty for `insert` and strictly ascending; `notes` strictly ascending; `tiers` is tier 0 alone unless `refuse` (valid bits, no macro at tier 0 alone); `votes >= 1`; `claims` strictly ascending in sort key | the field or claim | `sections.insertions.claims[i].*` |
| an insertion group has >= 2 strictly ascending `GroupMember`s, at least one `insert`, every member a valid `replace`/`insert` claim, no member in two groups (including `edits.groups`), `groups` strictly ascending | that group's first byte | `sections.insertions.groups[i]` |

Checked in this order, the claim rules for each claim in turn. That a
subject of a claim or a link names a subject of the shard, that a
subject's `id` and `rule` belong together, that `files` agrees with
`inputs`, that a `replace` is in an owned file, and that no rule of
`renamed` or of a subject is one that no rule table may hold, are
checked by reduce (§5.1), which reports them as `Input` errors naming
the shard.

### 4.8 From a run output

`api.md` §7.6 fixes what a run of a programmable transform hands over;
this is how `slip_script` writes it (`docs/wp/WP-092.md`):

| Run output (`api.md` §7.6) | In the shard |
|---|---|
| `RunOutput.transform`, `RunFailure.transform` | not written: it must equal `Script.id` of the request the job names, else the job fails (§3). `Edits.transform` is the request id |
| an `Edit` | a `replace` claim: `file`, `lo`, `hi`, `pieces` and `notes` as they are; `tiers` the edit's set, bit t for tier t; `subjects` empty; `reason` `none`; `votes` 1; `macro` given when the host knows the invocation |
| `groups` | `groups`: the indices are the claims' indices, since a run output has only `replace` claims and the same sort order |
| a `Report`, a `Changed` | the same record |
| `renamed` | `renamed` |
| `counters` | the shard's `counters` |
| a `RunFailure` | `failure`; its counters in the shard's `counters` |

Two requests of one run with one file, range and pieces are one `Edit`
there and one claim here; if they were made at different tiers, the
edit's `tiers` has both and so has the claim (`api.md` §7.6 rule 1).
Nothing of a run output is lost in the shard, and a
shard of a programmable transform has nothing a run output lacks except
`votes` and `macro`.

What a native producer has and `api.md` does not: subjects, links, and
the stances `keep`, `refuse` and `unresolved`. A list of what `api.md`
would need to offer them is in "Open questions".

## 5. Reduce

Reduce is a function

```
reduce(request, plan, round, the map shards of that round for the selected observers)
    -> (EditSet, opt<Declared>)
```

It reads the request and shards and nothing else: no source file, no
front end. The selected observers are in plan order, and **the index** of
an observer is its position in the plan.

### 5.1 Inputs

- A selected observer with no shard, or whose shard is not `ok`, is
  **unparsed**. Reduce counts it and goes on; it contributes nothing.
- Every `ok` shard must have an `edits` section with `scheme` 1 and
  `transform` the request's id. Otherwise reduce fails with an `Input`
  error naming the shard. A shard that breaks a rule of §4.7's last
  paragraph fails the same way, and so does one whose `renamed`, or the
  `rule` of one of its subjects, holds a rule that no rule table may hold
  (`verify.md` §2.1: an identity rule, a rule on a specialisation or a
  part, a namespace rule between a named and an unnamed namespace;
  `Rule::refusal`).
- An `ok` shard with a `failure` is a **failed run**. Reduce records the
  failure (§6) and takes nothing else from the shard.
- If no shard is `ok` and without a failure, the edit set is refused with
  `no_observer`.
- An `ok` shard without a failure has the section `free_in` (60) exactly
  when the request has a `free_in` (§3), and names only indices of it;
  anything else is an `Input` error of that shard (WP-943).

### 5.2 Subjects

1. **Union.** The subjects of all shards are joined by `id`. Two records
   of one `id` must have equal `rule` (anything else is an `Input` error:
   a key determines its rule). The joined record is a `seed` if any
   record is; else a `candidate` if any is; else a `follower`. `flags`
   are or-ed; `of` is the union; `display` is that of the least observer
   index. Links are joined as a set.
2. **Selection.** The **selected** subjects are the least set that holds
   every seed and, with one end of a link, the other. A follower is
   selected if every entity in its `of` is selected.
3. **Refusals of subjects**, each one refusal of the edit set (§6):

| Cause | Condition |
|---|---|
| `no_subject` | the request is a rename and there is no seed |
| `subject_read_only` | a selected subject or follower has `read_only` |
| `subject_unsupported` | a selected subject or follower has `unsupported` |
| `subject_unreachable` | a selected subject or follower has `unreachable` |
| `name_taken` | a selected subject or follower has `name_taken`; or the subject is a seed and some observer's `free_in` section says `taken` (§9.5), whether that observer has the subject or not |
| `mixed_follower` | a follower has some of its `of` selected and some not |

A candidate that is not selected is not a subject. A `replace` claim
whose `subjects` is not empty and holds no selected subject is treated as
`keep`; a `refuse` claim all of whose `subjects` are unselected is
dropped. A `replace` or `refuse` claim with some subjects selected and
some not is the refusal `mixed_set` at its site. A claim with no subject
is not touched by selection.

These rules are applied to collapsed claims (§5.3), whose `subjects` is
the union over the observers that made the claim: selection needs every
shard's subjects and links, and the collapse does not. A claim so turned
into a `keep` loses its pieces, leaves any group it was in, and is joined
with the site's `keep` claim if there is one.

### 5.3 Collapse

Claims are joined by site, then within a site by `(stance, pieces)`, a
copy piece compared by its file's path and its range. The join of claims
with one site, stance and pieces is one **collapsed claim**:

| Field | Join |
|---|---|
| `subjects` | union |
| `tiers` | bitwise or |
| `macro` | least, as in §4.3; absent if none has one |
| `reason` | least number other than `none` |
| `notes` | the least 8 of the union, by bytes |
| `observers` | the number of observers that made the claim |
| `votes` | the sum |
| `first` | the least 8 observer indices |

"Identical claims" are claims equal in site, stance and pieces. Ten
thousand observers that claim the same replacement of the same bytes are
one collapsed claim with `observers` 10000 and eight sample observers.

**Identity is strict.** The key of a spelled piece is part of it. Two
observers that replace one range with the same text and mean different
entities by it have made two different edits of one range (§5.4,
`divergent`). So have one that writes a spelled piece and one that writes
the same bytes as a literal, with one exception.

**One entity in two forms (WP-1101).** One token can declare an entity in
one observer and name it in another: `friend class T;` and `class T *p;`
declare `T` when nothing did before. The first observer writes a literal
piece, the second a spelled one. After §5.2, two `replace` claims with
different `pieces` are **joined** into one edit when all of these hold:

1. they are claims of the same site and give the same new bytes, piece by
   piece;
2. they differ only in that a piece is a literal in one and spelled in the
   other;
3. their `subjects` (of the collapsed claims) are equal and not empty: both
   say that the token is that entity.

The joined edit has the spelled piece, so its obligation stays; the
observers that have a reference at the place answer it (`verify.md` §10.3).
Its other fields are joined as in the table above, an observer that made
both claims is counted once, and it is in the groups of both forms (§5.5).
Everything else stays `divergent`: other bytes, other subjects or none, a
piece of another kind, a third form. Insertion claims are not joined.

This is decided, for M2 and for a script alike: `divergent` refuses, and
reduce does not accept a site on equal text alone. The case it costs is
an overload set seen differently: two observers that resolve one call to
two different overloads of the renamed name (a type that differs between
configurations) write spelled pieces with different keys, and the rename
is refused where a text-only identity would have accepted it. The
refusal names the site and both observers. A spelled piece that carries
a set of keys, joined across observers by union when the text is equal,
with the obligation holding when the name denotes one of them, would
accept it by weakening the check to "one of the entities some observer
meant"; it is not in this specification, and it would need the trusted
base's agreement (`verify.md` §10) and `api.md` §7.6 to say so.

The join is associative and commutative, so the collapsed claims do not
depend on the order or the grouping in which shards are read. Insertion
claims collapse the same way by `(file path, at, side, rank)` and within
a site by `(stance, token, pieces)` (WP-174); two insertions of different
`side` or `rank` at the same offset are distinct sites. Reports,
`changed` entries are joined the same way, each by its whole record with
places by path, and failures by `(kind, message, place)` (§6; `rendered`
and `refusal` are the first observer's), to a record with `observers` and
`first` (§6).

### 5.4 Outcome of a site

For each site, from its collapsed claims after §5.2's treatment of
unselected subjects:

| The site has | Outcome |
|---|---|
| `replace` claims with one `pieces`, and nothing else | **live**: a candidate edit |
| `replace` claims with one `pieces`, and `unresolved` | **live** |
| `replace` claims with two or more different `pieces` | rejected: `divergent` (`api.md` §7.1 rule 3a), unless they are two that §5.3 joins: then as one `pieces` |
| `replace` and `keep` | rejected: `contested` |
| `refuse` (whatever else) | rejected: `site_refused` with the reason |
| `keep` only, or `keep` and `unresolved` | **kept**: listed, not an edit |
| `unresolved` only | **unresolved**: residue of category `dependent` (§8.4) |

A live site whose claims were made at tier 1 in some observers and at
tier 0 in others is live; both bits are in the edit.

**Geometry.** Live sites are not empty ranges. Two ranges of one file
**cross** if they share a byte and neither is within the other; `a` is
**properly inside** `b` if it is within `b` and is not `b`. A **claimed
site** is a site at which some `replace` claim remains after §5.2,
whatever the table or the rules below make of it: a live site, and a
rejected one (`divergent`, `contested`, `mixed_set`, `site_refused`, or
by a rule below). The ranges a claimed site **copies** are the places of
the copy pieces of every such claim of it.

**Every claimed site blocks**, live or not: a live site that crosses it,
crosses what it copies, or nests in it is rejected as it would be if the
claimed site were live, with the cause it would then get, exactly as a
rejected site's kept and unresolved ranges still contest. So more
disagreement never accepts more: an observer that disagrees about a site
turns it from live to rejected, and the site goes on blocking what it
blocked (`spec/landed/edits/WP-062.md` §5). Each rule below is applied to
the live sites that the rules before it left, against every claimed
site:

| Cause | Rejected |
|---|---|
| `contested` | a live site, when a kept or unresolved range of another site shares a byte with it |
| `overlap` | a live site that crosses a claimed site, or a range a claimed site (itself included) copies; and a live site that copies a range a claimed site crosses. Of two live sites that cross, both; of a live site and a live edit whose copy it crosses, both (`api.md` §7.1 rule 3) |
| `cyclic` | say a site **draws on** another when the other is properly inside a range the first copies. Every live site on a cycle of that relation over the claimed sites, a cycle of one included: `replace(x, copy(r))` with `x` properly inside `r` (`api.md` §7.1 rule 3b) |

What is left is a family of live ranges in which any two are disjoint or
nested, none crosses a claimed site or a range one copies, and copies are
well-founded. An edit
within a copied range and an edit that contains one are not conflicts;
§7.1 says what they mean. An edit of exactly a copied range is not
applied to the copy (`api.md` §7.1 rule 3).

**Insertion sites** (WP-174) follow the same outcome table by `(file path,
at, side, rank)`: unanimity on `(token, pieces)` makes a live insertion;
two distinct `(token, pieces)` give `divergent`; `refuse` wins as
`site_refused`; `keep` contests as `contested`. An insertion in a file
the request does not own is an `Input` error in pass 1 (§5.1). In
geometry: a `keep` or `unresolved` range strictly containing `at`
(`lo < at < hi`) rejects the insertion with `contested`; an insertion's
`copy` piece participates in `overlap`, `cyclic` (draws on every replace
properly inside the copy and every insertion whose bound token is within
the copy), and `file_differs`. In §5.5's effect fixpoint, an insertion
strictly inside a claimed replace range (`e.lo < at < e.hi`) is effective
only if carried by an effective copy whose range contains its bound token
with no replace member properly inside that copy strictly containing `at`;
otherwise both the insertion and its innermost containing replace edit are
rejected with `contested`. An insertion at the boundary of a replaced
range (`at == e.lo` or `at == e.hi`) is not contested.

**File agreement.** For every file named by a live site or copied by a
live edit, every `ok` shard that has the path in `inputs` or in `files`
must give it the same size and content digest. Otherwise every live site
of the file, and every live edit that copies from it, is rejected with
`file_differs`: the file changed while the phase ran, or two observers
read different files through one real path.

### 5.5 Groups

Two edits are **tied** if some shard has them in one group (§4.4). The
**atomic groups** of the run are the classes of live and rejected edits
under the transitive closure of "tied"; an edit tied to nothing is a
group of its own. Under an `indivisible` request all edits are one
group. So two observers that see one edit in different groups have made
one larger group: all or none is transitive (`api.md` §7.6 rule 2).

A group is **rejected** if any edit of the group is at a rejected site,
or any refusal of §5.2 applies to a subject one of its claims names. All
rejections of §5.4 are computed first, over the live sites of every
group; then groups are rejected. A site that was rejected for crossing a
site of a group that is itself rejected stays rejected. A live site
rejected with its group, and with no refusal of its own, is refused with
`with_group`: its `other` is the least site of a member of the group
that has a refusal of its own, absent if a refusal of §5.2 alone took
the group down. Under an `indivisible` request there is no `with_group`
refusal: the set's `refused` state says it.

**Effect.** Every claimed site (§5.4) contains, whatever became of it;
only an edit that remains (a live site not rejected) **carries**. A
claimed site is **outermost** if it is within no other claimed site, and
**effective** if it is outermost or is drawn on, through a copy in which
no claimed site properly inside the copied range contains it, by an
effective edit that carries. Its **innermost container** is, of the
claimed sites that properly contain it, the one that starts last, and of
those the shortest (in a family without crossings, the innermost). An
edit that is not effective would be accepted and change nothing: its
bytes are replaced by an edit around it, and nothing carries it
elsewhere. Reduce publishes no such edit. Every remaining edit that is
not effective is rejected with `buried`, and so is the innermost
container of every claimed site that is not effective, if that container
is an edit that remains; then the groups of both (`api.md` §7.1 rule 3c:
an edit that replaces a range without copying it, over an edit some
observer asked for inside it, is a disagreement between two requests,
and both are rejected). A `buried` refusal's `other` is the site's
innermost container, or for a container the least claimed site it was
buried for, the least of the two if it is both. This is repeated until
every remaining edit is effective. A repetition only rejects, and it
ends because the set shrinks.

The one way in which one more shard can make an edit accepted that was
`buried` without it is the effect: the shard's edit copies a range the
buried edit is inside, and carries it (as in an exchange of two ranges
with an edit inside one). That is what the effect means, not a
disagreement let through (`spec/landed/edits/WP-062.md` §5). §5.2's
treatment is of every shard as well: one more shard can select or
deselect a subject, or name one at a claim, so that a `replace` becomes
a `keep` or a `mixed_set` becomes an edit. So is the comparison of subjects
by which §5.3 joins two forms: one more shard can name the subject that
one of the two claims lacked.

**Every `replace` is explained.** Every site at which some shard claims
a `replace` is an edit of the set, the site of a refusal, or `kept`
(§5.2 made the claim a `keep`); or the set is refused as a whole, under
an `indivisible` request or with a refusal of no site.

The edits of the edit set are the edits that remain. If there are none
the edit set's `state` is `refused`: with the refusals that explain it,
or with `no_edit` if no `replace` claim remains after §5.2's treatment
(none was made, or every one was turned into a `keep`;
`spec/landed/edits/WP-062.md` §4).

### 5.6 Cost

Reduce must run in memory that does not grow with the number of
observers or of claims, with one exception: the edit set lists the
unparsed observers (§6), 32 bytes each, and that list is the one thing
reduce holds that grows with the observers (a million unparsed observers
are 32 MiB). Otherwise:

- Shards are read in runs of at most `fan_in` (default 64) in plan order.
  Each run is merged by site into a temporary file of collapsed claims
  under `tmp/` of the store; temporary files are merged `fan_in` at a time
  until one remains. Collapsed claims have bounded size apart from their
  pieces (`first` holds at most 8 indices, `notes` at most 8 entries;
  `subjects` is bounded by the distinct entities at one token), so a site
  claimed by every observer costs one record at every level. Reports,
  `changed` entries and failures are merged the same way.
- At any time reduce holds at most `fan_in` shards' `edits` sections, the
  joined subjects, links and rules, and one buffer per open temporary
  file.
- File agreement reads each shard's `inputs` once, in a second pass over
  the shards, keeping only the paths of live sites and of copied files.
- The first level may run on several threads (one run of shards each).
  By §5.3 the result is the same. The runs' joined states are folded in
  run order; a run is started only while it is fewer than `W` runs ahead
  of the earliest run not yet folded, `W = WINDOW_PER_THREAD × threads`
  with `WINDOW_PER_THREAD` 4, so at most `W` runs' joined states wait to
  be folded, and the earliest run not yet folded can always be started.

What grows with the transform and not with the observers is held in
memory, one record of bounded size apart from its pieces for each: the
paths some shard's `files` names, with the distinct `(size, content)` the
shards give each; the live sites (§5.4); the claimed sites, with the
ranges they copy; the sites with a kept or unresolved range; the
refusals of sites; the joined reports, `changed` entries and failures;
the distinct edits that are members of a group, unless the request is
`indivisible` (§5.5); and the edit set made of them. This is a statement
of what is held, not a bound beyond the transform's size.

Work is `O(C log C)` in the total number of claims `C` in the worst case
and `O(C)` when the collapsed claims fit in one run. Reduce registers the
counters of §6.3.

Reduce also counts exactly the most it held at once, as the counters
`reduce.peak.*` of `Reduced::peak` (§5.7): `sections`, the shards'
decoded `edits` sections (at most one per thread); `files`, the open
temporary files (at most `fan_in + 1` per thread); `records`, the
collapsed records of one run or one merge; `waiting_runs`, the runs'
joined states waiting, the run just finished included (at most `W`); and
`unparsed`, the observers the set lists as unparsed. They depend on
`fan_in` and `threads`, which the edit set does not (§1 rule 3), so they
are returned beside it, never in its `counters`: they are informational
and no part of its identity.

### 5.7 Interface

`slip_reduce`:

```rust
pub struct Options { pub fan_in: usize, pub threads: usize, pub scratch: PathBuf }

pub trait Shards: Sync {
    /// The bytes of the stored shard of the observer at `index` of the
    /// plan, or `None` (unparsed). Their trailer is the `shard` of its `Basis`.
    fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String>;
    fn len(&self) -> usize;
    fn observer(&self, index: usize) -> Digest;
}

pub struct Reduced { pub edits: EditSet, pub declared: Option<Declared>, pub peak: Peak }

/// §5.6: the most reduce held at once; `Peak::counters` names them
/// `reduce.peak.files`, `.records`, `.sections`, `.unparsed`, `.waiting_runs`.
pub struct Peak { pub sections: u64, pub files: u64, pub records: u64,
                  pub waiting_runs: u64, pub unparsed: u64 }

pub const WINDOW_PER_THREAD: usize = 4;

pub fn reduce(request: &Transform, request_id: Digest, plan: Digest, round: u64,
              shards: &dyn Shards, options: &Options) -> Result<Reduced, ReduceError>;

pub enum ReduceError { Input { observer: Digest, message: String }, Io(String), Options(String) }

/// §6.2, from an edit set alone: `None` for a refused one.
pub fn declared(set: &EditSet) -> Result<Option<Declared>, String>;
```

`Shards` is `Sync` and gives the bytes of each stored shard: reduce
decodes them, and the id in the basis is their trailer, of the very bytes
decoded (decoding drops an ignorable section, so re-encoding is not that
id); the second pass compares the ids of what each pass read. A plan
that names one observer twice is an `Input` error at the second index
that names it. `fan_in < 2` and `threads == 0` are `ReduceError::Options`. The
counter `reduce.runs` of an earlier draft of §6.3 is not written: it
depends on `fan_in`, which by §1 rule 3 the edit set does not
(`spec/landed/edits/WP-062.md` §1, §8).

`slip_reduce` depends on `slip_model` only. `Shards` is implemented over
the store by `slip_cli` and over a vector by tests.

## 6. The edit set

Kind `EDTS`, version 3 or 4, deterministic. One required section `set`
(id 1), and two optional critical sections: `insertions` (id 2, WP-174;
omitted when empty so edit sets without insertions keep their exact
bytes and content ids) and `pins` (id 3, WP-193, `migrate.md` §8: the pin
sets of the site refusals of a namespace migration's `refuse` claims and,
from WP-193 fix round 4, of its `contested` sites; omitted when empty so
edit sets without pin sets keep their exact bytes and content ids). The **edit set id** is the container's content id.

```
EditSet := scheme:     uv                    1
           plan:       digest
           round:      uv
           transform:  digest                the request id
           basis:      digest                H("slip.basis.v1", list<Basis>): the shards reduced
           state:      SetState
           files:      list<FileRef>         canonical real paths of files, sorted by path; exactly the files the records below name
           subjects:   list<Subject>         the selected subjects and followers, joined (§5.2); sorted by id
           rules:      list<Rule>            the `renamed` rules of the shards, joined (§6.2); a rule table
           edits:      list<Edit>            sorted by (file, lo, hi), no two with one range; empty unless accepted
           groups:     list<list<uv>>        the atomic groups of two or more of `edits`, as §4.4; empty under
                                             an `indivisible` request, where all of `edits` is one group
           changed:    list<Exempt>          sorted by (key, place, reason), no two equal
           kept:       list<Place>           sorted by (file, lo, hi), no two equal
           unresolved: list<Place>           the same
           refusals:   list<Refusal>         sorted as below
           reports:    list<Reported>        sorted as §4.5 sorts reports, no two equal in that key
           failures:   list<Failed>          sorted by (kind, message, place), no two equal in that key
           unparsed:   list<digest>          observers without an `ok` shard; in plan order
           counters:   list<Counter>         §6.3; sorted by name
           instances:  list<Seen>            §9.4, §10.5; sorted by `instance` as §4.5 sorts instances, no two equal
           unresolved_reasons: list<UnresolvedReason>  version 4 (WP-154): reasons on `unresolved` sites; sorted by (place, reason, text), no two equal

UnresolvedReason := place:     Place         one of `unresolved`
                    reason:    Reason        `outcome_only`
                    text:      str           reason text for reports
                    observers: uv
                    first:     list<digest>  least 8 observer indices, in plan order

Basis    := observer: digest, shard: opt<digest>      in plan order; `shard` the content id, absent if unparsed
SetState := accepted = 0 | refused = 1

Edit := file: uv, lo: uv, hi: uv
        pieces:    list<Piece>       a copy's file is an index of this set's `files`
        subjects:  list<KeyId>       sorted, no two equal
        tiers:     uv                the tier rules of a `replace` claim (§4.7)
        macro:     opt<MacroSite>
        notes:     list<bytes>       sorted, no two equal; at most 8
        observers: uv
        votes:     uv
        first:     list<digest>      the observers of the least 8 indices that made the claim, in plan order

Exempt   := key: KeyId, place: Place, reason: bytes
            in_force:  bool          an accepted edit shares a byte with `place` (§6.2)
            observers: uv
            first:     list<digest>

Reported := report: Report           §4.5, its place in this set's `files`
            observers: uv
            first:     list<digest>

Failed   := failure: Failure         §4.6; `rendered` and `refusal` those of the first observer
            observers: uv
            first:     list<digest>

Seen     := instance: Instance       §4.5, its place in this set's `files`
            observers: uv            the observers whose shard has it
            first:     list<digest>

Refusal := cause:     Cause
           file:      opt<uv>         present iff the cause is of a site (`Cause` below)
           lo:        uv              0 when `file` is absent
           hi:        uv              0 when `file` is absent
           reason:    Reason          for `site_refused`; else `none`
           subject:   opt<KeyId>      the subject, for a refusal of a subject (absent for `no_subject`); else the least
                                      subject of the site, if any (absent for `no_observer`, `rule_conflict`, `no_edit`)
           display:   opt<str>        the subject's display name (from joined subjects, §5.2), absent when `subject`
                                      is absent (version 3, `docs/wp/WP-160.md`)
           macro:     opt<MacroSite>  absent unless of a site
           other:     opt<Place>      for `contested` by another range, `overlap` and `buried`: the least other range
                                      involved; for `with_group`, the least member of the group with a refusal
                                      of its own, if any; absent for every other cause
           observers: uv
           first:     list<digest>

Cause := no_observer = 0 | no_subject = 1 | subject_read_only = 2 | subject_unsupported = 3
       | subject_unreachable = 4 | name_taken = 5 | mixed_follower = 6 | mixed_set = 7
       | site_refused = 8 | contested = 9 | divergent = 10 | overlap = 11 | file_differs = 12
       | cyclic = 13 | buried = 14 | rule_conflict = 15 | no_edit = 16 | with_group = 17
       | header_units = 18
```

The causes **of a site** are `mixed_set`, `site_refused`, `contested`,
`divergent`, `overlap`, `file_differs`, `cyclic`, `buried` and
`with_group` (§5.2, §5.4, §5.5). The others are of the set: the refusals of a subject (§5.2),
`no_observer` (§5.1), `rule_conflict` (§6.2), `no_edit` (§5.5) and
`header_units` (§4.2, guard G1: the set would be accepted with an
`insert` edit, and an observer of the plan could know a header unit;
no `subject`; `observers` and `first` count those observers, in plan
order, selected or not; a set with one is refused).
`no_edit` stands only in a set with no edit and beside no refusal that
needs a `replace` claim (`contested`, `divergent`, `overlap`,
`file_differs`, `cyclic`, `buried`, `with_group`): it says no observer
claimed one. A
refused set has at least one refusal.

Refusals are sorted by `(cause, file, lo, hi, subject)`, an absent `file`
or `subject` before any present one; no two are equal in that key. For a
refusal of a subject, `observers` and `first` count the observers whose
shard set the flag (for `no_subject`, `no_observer`, `no_edit` and
`rule_conflict`: 0 and empty). For `contested`, they count the observers
that claimed `keep`; for the others (`with_group` included), the
observers of the rejected claims.

Failures are joined by `(kind, message, place)`: the same failure in many
observers is one record with a count (`api.md` §2.8 rule 3).

A refused edit set keeps every list but `edits` and `groups`: they are
the report.

`instances` (since version 2, `docs/wp/WP-139.md`) joins the shards'
instances (§4.5) by the whole record, with the observers that have it.
Reduce keeps those whose place is the range of an accepted edit or of a
refusal of a site; the others (at a site that made no edit and was not
refused, or whose claims went another way) say nothing a reader acts
on. `Refusal.display` (since version 3, `docs/wp/WP-160.md`) carries the
joined display name (§5.2 rule 1) of `Refusal.subject` so that a refusal
naming a subject not in `EditSet.subjects` (such as `mixed_follower` or
an unselected subject of `mixed_set`) is printed with its display rather
than its key id (§10.5). Changing the container version byte from 2 to 3
changes every edit set content id — sets with no refusal included — and
every content id built from one (`Overlay`, `TransformResult`,
`TransformRun`). `unresolved_reasons` (version 4, WP-154 §5.2) carries the reasons left
on `unresolved` sites (such as `outcome_only` with the specialisation
and context text). A writer writes version 4 iff `unresolved_reasons` is
not empty, else version 3, so every edit set without `unresolved_reasons`
keeps its version-3 bytes and content id; a reader reads version 3 as
`unresolved_reasons` empty and refuses a version-4 container with an
empty `unresolved_reasons` list. Older versions (1 and 2) are refused
(`model.md` §2, `UnsupportedVersion`): no reader of earlier versions is
kept before a release.

**Migration residue** (`migrate.md` §8.3). The optional critical section
4, `residue`, belongs to an accepted edit set. Its list records
`path: bytes, lo: uv, hi: uv, expected_entities: list<digest>,
reasons: list<str>, observers: list<digest>` in that order. Entries are
strictly ascending by physical `(path, lo, hi)` and each list is strictly
ascending. Reasons are nonempty. The sites correspond exactly to the
located eligible refusals kept in the set. An insertion uses `lo == hi`.
No site may carry a nonempty pin list. Omit the section when there are no
entries. An accepted set may contain just residue and no edits.

### 6.1 Invariants

The rows are checked in order. Within a row, its lists in field order,
the elements of each in order, and every rule of the row for one element
before the next element (`spec/landed/edits/WP-061.md` §2 lists each
row's rules and messages).

| Rule | Offset | JSON path |
|---|---|---|
| `scheme` is 1 | the field | `sections.set.scheme` |
| `basis` is the tagged digest of the list implied by `unparsed` and the reader's shards | not checked by the format | — |
| every `files` path canonical (`transform::is_canonical`) and not `/` (§2.1) | that `FileRef` | `sections.set.files[i]` |
| `files` strictly ascending by path | that `FileRef` | `sections.set.files[i]` |
| the subject rules of §4.7: ascending by id, then `of`, then the flags, each over the whole list | that subject, its `of`, its `flags` | `sections.set.subjects[i]`, `….of`, `….flags` |
| `rules` strictly ascending as a rule table | that rule | `sections.set.rules[i]` |
| `edits` and `groups` empty if `state` is `refused` | the first edit, else the first group | `sections.set.edits[0]`, `sections.set.groups[0]` |
| `edits` strictly ascending by `(file, lo, hi)`; `lo < hi`; no two of one file cross, and none crosses a range an edit copies (§5.4) | that edit | `sections.set.edits[i]` |
| the piece rules of §4.7 | that piece | `sections.set.edits[i].pieces[j]` |
| an edit's `subjects` and `notes` strictly ascending; its `tiers` obey the tier rules of a `replace` claim (§4.7) | the field | `sections.set.edits[i].subjects`, `….notes`, `….tiers` |
| the group rules of §4.7, over `edits` | that group | `sections.set.groups[i]` |
| every place within its file's size, and a `changed` place nonempty except for an inactive flat projection (§8.7.2); a refusal without `file` has `lo` and `hi` 0 | that record | its path |
| every file is named by a record: an edit, a copy piece, a `changed`, `kept` or `unresolved` place, a refusal's `file` or `other`, a report's place, a failure's `refusal.subject` | that `FileRef` | `sections.set.files[i]` |
| a `changed` entry's `in_force` is true iff an edit shares a byte with its place (§6.2) | the field | `sections.set.changed[i].in_force` |
| `first` has at most 8 entries and at most `observers`; `notes` at most 8 | the field | its path |
| `changed`, `kept`, `unresolved`, `refusals`, `reports`, `failures` strictly ascending in their keys | that record | its path |
| a refusal's `reason` is not `none` and not `outcome_only` iff its cause is `site_refused` | the field | `sections.set.refusals[i].reason` |
| a refusal's fields against its cause (§6): `file` present iff of a site; `subject` present for a refusal of a subject but `no_subject`, absent for `no_subject`, `no_observer`, `no_edit`, `rule_conflict`, `header_units`; `display` absent when `subject` is absent, and equal to that subject's `display` in `subjects` when both are present; `macro` absent unless of a site; `other` only for `contested`, `overlap`, `buried`, `with_group`; `observers` 0 for `no_subject`, `no_observer`, `no_edit`, `rule_conflict`; `no_edit` only with no edit and beside no refusal that needs a `replace` claim | the field, or the refusal for `no_edit` | `sections.set.refusals[i].file`, `….subject`, `….display`, `….macro`, `….other`, `….observers`, `sections.set.refusals[i]` |
| the counter rules of `model.md` §8.1: the name form, strictly ascending by name | that counter's name, that counter | `sections.set.counters[i].name`, `sections.set.counters[i]` |
| `state` is `refused` if there is a refusal of a subject, `no_observer`, `rule_conflict`, `header_units`, or no edit (except admitted residue or a flat identity under §8.7.2). A refused set has a refusal | the `state` field | `sections.set.state` |
| `instances` strictly ascending by `instance`; each place the range of an edit (or contained in one for a flat projection under §8.7.2) or of a refusal of a site; an instance's `subjects` strictly ascending; `first` as above | that record, its `subjects`, its `first` | `sections.set.instances[i]`, `….instance.subjects`, `….first` |
| `unresolved_reasons` (version 4): non-empty in version 4 (absent in version 3); strictly ascending by `(place, reason, text)`; each `place` in `unresolved`; `reason` is `outcome_only`; `first` as above | the list, that record, its `reason`, its `first` | `sections.set.unresolved_reasons`, `…[i]`, `…[i].reason`, `…[i].first` |
| `insertions` (section 2, WP-174): non-empty when present (omitted only when all five lists are empty); `edits` and `groups` empty when `state = refused`; `edits` strictly ascending by `(file, at, side, rank)`, valid `at`, `token`, non-empty valid `pieces`, tier 0 only (no macro), non-empty strictly ascending `subjects`, `notes`, `observers >= 1`, `votes >= observers`, `first`; `groups` valid mixed/insertion groups disjoint from `set.groups`; `kept` and `unresolved` strictly ascending valid `InsertSite`s; `refusals` strictly ascending by `(cause, file, at, side, rank, subject)` with site causes, valid `reason` (not `none` and not `outcome_only` iff `site_refused`), `display`, `other`/`other_insert` (mutually exclusive) and `first`. Files named by section 2 satisfy row 12; copies in `insertions.edits` participate in row 7; an accepted set needs at least one `set.edits` or `insertions.edits` entry and a refused set needs at least one `set.refusals` or `insertions.refusals` entry | that record or field | `sections.insertions.*` |
| `pins` (section 3, WP-193, `migrate.md` §8.2): non-empty when present (omitted when empty); each `site` within `set.files`; entries strictly ascending by `site`; each entry's `pins` strictly ascending and every pin key present in `set.subjects`; each entry's `reasons` strictly ascending, never `none` or `outcome_only`, empty exactly when the site's refusal has cause `contested` (WP-193 fix round 4: a `contested` site of a namespace migration pins the rejected claim's subjects); every `site` names a site refusal in `set.refusals` (`file` present) or `insertions.refusals` | that record or field | `sections.pins`, `sections.pins[i]`, `….site`, `….pins[j]` |

Not checked by the format: the order of `unparsed` and of a `first`
list (plan order, which needs the plan), the values of `observers` and
`votes` beyond the rows above (which need the shards), and that
`groups` is empty under an `indivisible` request (which needs the
request).

That copies are well-founded and every edit effective (§5.5) is not
checked by the format: apply checks both and refuses a set that breaks
either (§7.1).

### 6.2 Declared changes of an edit set

Reduce derives `Declared` (`verify.md` §2) from an accepted edit set. A
refused one has none.

- **`rules`**: the union of
  - the `renamed` rules of every shard that is `ok` and has no failure,
    which are also the set's `rules`; and
  - the `rule` of every selected subject and follower that has one.

  Two rules with one `(parent, kind, name, disc)` and different targets
  refuse the edit set with `rule_conflict`: two observers disagree about
  what an entity is called in the pre-image. So do two rules, of any
  kind, with one target `(to_parent, kind, to_name, disc)` and different
  `(parent, name)`: two entities of the post-image are called one key of
  the pre-image, which no rule table holds (`verify.md` §2.1, "One way to
  each key"). What `verify.md` §2.1 calls "Namespaces merge" is one rule
  whose target is also the key of a namespace that the post-image still
  has unmapped, never two rules; a namespace split in two is declared per
  member or per nested namespace (`verify.md` §2.3).
- **`changed`**: the keys of the `changed` entries that are in force: an
  edit of the set shares a byte with the entry's place.
- **`created`, `removed`**: empty.
- **`files`**: the request's `ownership` when `rules` is not empty, else
  absent (`verify.md` §2: a container holds the run's files exactly when
  it has rules).
- **`tokens`** (WP-154 §5.2): each landing of a `dependent` piece of the
  set's accepted edits in the post-image, computed from the edit set
  alone by `slip_model::landings::dependent_landings` (the same layout
  calculation apply uses for spelling obligations when there are no
  insertions, §7.1): `(file, lo, hi, was, now)` sorted by `(file, lo)`.
  `set.instances` is never read to derive `tokens`. When no edit or
  insertion has a `dependent` piece, `tokens` is empty and `Declared`
  keeps its earlier version. With insertions (WP-174), post-image
  offsets depend on file bytes (indentation and line endings of each
  bound token's line), so landings are no longer a function of the edit
  set alone; `slip_model::landings` (`layout`, `landings`,
  `dependent_landings`) and `slip_reduce::declared` fail closed
  (`LayoutError::DependentWithInsertions`) whenever an edit set has both
  any insertion and any `dependent` piece (whether in a replace edit or
  inside an insertion). The calculations that give post-image offsets
  of spelled text from the edit set alone (`slip_model::landings::landings`,
  `Layout::landings` and `Layout::for_each_spelled`) refuse any edit set
  with an insertion, dependent pieces or not: `LayoutError::Invalid`, or
  `LayoutError::DependentWithInsertions` when the set also has a
  `dependent` piece. With insertions, only apply's composition knows
  where text lands (§7.1).

That `Declared` is derived by untrusted code is the design: a rule that is
wrong or missing cannot make two different programs compare equal
(`verify.md` §2.1). An in-force `changed` entry binds the comparison to
its written place (DECL 7, `verify.md` §2.2 and §4.5). A supplied
subset of those keys in `check` retains that scope. The edit set lists every entry with its place, its reason and
whether it is in force; the report prints them; a rename exempts none
(§9.4 says why: WP-139's second review); and a spelled piece inside an exempt unit is
still checked (`verify.md` §10).

### 6.3 Counters

In `EditSet.counters`:

| Counter | Meaning |
|---|---|
| `reduce.shards` | `ok` shards read |
| `reduce.unparsed` | selected observers without one |
| `reduce.failed_runs` | `ok` shards with a failure |
| `reduce.claims` | claims read |
| `reduce.claims.replace`, `.keep`, `.refuse`, `.unresolved` | by stance |
| `reduce.sites` | distinct sites |
| `reduce.sites.live`, `.kept`, `.unresolved`, `.rejected` | by outcome (§5.4) |
| `reduce.subjects`, `reduce.subjects.selected` | joined subjects; selected ones, followers included |
| `reduce.groups`, `reduce.groups.rejected` | atomic groups (§5.5), edits tied to nothing included |
| `reduce.edits` | edits in the set |
| `reduce.edits.shared` | edits claimed by more than one observer |
| `reduce.edits.max_observers` | the largest `observers` of an edit |
| `reduce.edits.nested` | edits that are not outermost |
| `reduce.files` | files with at least one edit |
| `reduce.reports.note`, `.review`, `.error` | joined reports by severity |
| `reduce.changed`, `reduce.changed.in_force` | joined `changed` entries |
| `reduce.rules` | rules declared (§6.2) |

Reduce also sums, over the `ok` shards, each shard counter whose name
starts with `api.` or `edits.`, and writes the sum under the same name;
for `api.peak_bytes` it writes the largest. A shard that lacks a counter
adds nothing to it.

Map shards that carry a transform add to their `counters`:
`edits.claims`, `edits.claims.replace`, `edits.claims.keep`,
`edits.claims.refuse`, `edits.claims.unresolved`, `edits.subjects`,
`edits.links`, `edits.groups`, `edits.reports`, `edits.changed`,
`edits.files`; and a programmable transform's run adds those of `api.md`
§7.6 rule 6.

## 7. Apply

### 7.1 The overlay

`slip_apply` turns an accepted edit set into an **overlay**: for each file
with an edit, the post-image bytes, and for each spelled piece, where its
text landed.

For an accepted migration with residue, apply copies the `residue` list
verbatim into optional critical section 3 of the overlay. Include the
checked pre-image file even if the post-image is identical, so the
residue's physical pre-image range and content are bound to the overlay.
The section is omitted for an empty list and leaves existing overlay
bytes unchanged.

For a D-1 candidate (`migrate.md` §11.9), optional critical section 4
`spelling_roles` records the Kiln written-name role required by each
observer of an ordinary spelling obligation. Each row is `spelling: uv`,
`observer: digest`, `role: u8`, `pre_lo: uv`, `pre_hi: uv`, and
`candidate_only: bool`, prefixed by the row count. Rows are strictly
ascending by `(spelling, observer)`. An observer that reads a place more than
once has a row for each entity that it names there
(`spec/landed/migrate/WP-1132.md`). The spelling index must name an
ordinary obligation, and the role must be defined by the plan's Kiln pin.
The two offsets locate the physical candidate in that file's pre-image.
An exact applied span or unchanged range must map those offsets to the
spelling obligation's range in the post-image.
`candidate_only` is true if no ordinary edit independently requires the slot.
The section is present only when it has a row. The ordinary obligation
numbering and the bytes of overlays without role requirements are unchanged.

**What the edits mean.** The edits of one file are disjoint or nested
(§5.4). For a range `r` of a file, the **text of `r`** is the bytes of
`r` in which each edit that is properly inside `r`, and within no other
edit properly inside `r`, is replaced by its **expansion**. The expansion
of an edit is its pieces in order: a literal's bytes; a spelled,
identifier or dependent piece's `text`; for a copy, the text of the
copied range. The **post-image** of a file is its bytes in which each
outermost edit (§5.5) is replaced by its expansion. The layout of
expansions and where spelled and dependent pieces land in the post-image
depend on the edit set alone (not on file bytes) when the edit set has no
insertions, and live in one shared implementation, `slip_model::landings`
(WP-154 §5.2), used by both apply (step 5) and `slip_reduce::declared`
(§6.2). With insertions, indentation and line endings come from the
file's bytes: apply records spelling obligations during composition, and
edit sets that combine insertions with `dependent` pieces fail closed
(§6.2).

So an edit properly inside a copied range is applied to the copy; an
edit of exactly the copied range is not, which is what lets two ranges be
exchanged; and an edit inside another edit's range is not applied at its
own place: it appears wherever a copy carries it.

**Insertions** (WP-174). Before composing a file with insertions, apply
checks §4.2's map-side rule for every insertion (its gap, and no
directive in it or around its offset) and the clamp rule below, refusing
the set as `Invalid` if one fails. The check lexes the file: comments
(their openers and closers read through splices), string, character and
raw string literals (with their encoding or raw prefixes and their
ud-suffixes, so `L"x"` and `"ab"_s` are one literal each; fix round 10),
pp-numbers (with digit separators and universal character names) and
other tokens, with §4.2's white space between them (a NUL, a BOM at the
file's start, Unicode white space). It reads a line splice as `\` or `??/`,
then `[ \t\f\v]*`, then `\r\n`, `\n` or a lone `\r`, and a lone `\r` as
a line ending (the narrow reading), and, when the file holds a `\n\r`,
also with `\n\r` as the splice's line ending, as clang reads it (the
wide reading; §4.2); when the file holds a NUL, the wide reading also
takes NULs in the white space of a block comment closer's splices. Apply does not know whether trigraphs are on, so it
lexes the file under each splice reading twice, once reading `??/` and
`??=` as trigraphs and once not. When the file holds an `R` before a
`"` (through splices), it also lexes it with raw strings off, and when
it holds a `'` after an identifier character, `.`, `+`, `-`, `}` or a
line ending, with digit separators off (§4.2; fix round 12). A failure
under any reading refuses the set, §4.2's rule on directives included,
and so does an offset between a `\r` and its `\n`. A directive's end
is the latest over every reading, with every `<` that has a later `>`
on its line read both as a header name and as a punctuator (§4.2; fix
rounds 11 and 12). An insertion travels with every copy whose range
contains its bound token (unless a replace edit properly inside that copy
strictly contains its offset, or a replace edit properly inside that copy
covers the bound token and has a copy of its own within its range that
contains the whole bound token); if a root replace edit covers its bound
token and a copy carries the insertion, it is emitted only in the copy
and does not remain at the old offset.

**Line breaks in directives** (WP-369). An edit whose expansion holds a
line break (`\n` or `\r`), whichever piece writes it (spelled, literal,
dependent or a copy's text; an identifier piece holds none, §2.2), is
looked at only when, under one of the readings above, it **ends inside a
preprocessing directive** of its file (after the directive's first byte,
at or before its line ending; a spliced continuation is part of the
directive) **and does not hold all of it**. Such an edit refuses the set
as `Invalid` unless the directive still runs to its end through it: the
file's bytes before the edit, the expansion, then the directive's bytes
after the edit, read the same way, must end in one directive, which
starts at the directive's own start when the edit starts inside it. So:

- a line break written right after a splice (a `\` the line break
  continues) is kept: the directive goes on;
- an edit that takes in the directive's line ending, or holds the whole
  directive, is not looked at: it writes where the directive ends itself;
- an edit that starts inside a directive and ends after it is not looked
  at either (it takes in the line ending).

Any other line break would end the directive there and change the file's
directive structure: a tier-2 edit (§2.2) is inside a `#define`'s
replacement list, where Kiln's range holds no line break but a splice's,
and its replacement must not add one. An edit with a line break that
meets a stretch where apply follows more readings at once than it lexes
refuses the set as `Invalid` too.

*Order.* At one offset, insertions are written in `(side, rank)` order:
`after` before `before`, then ascending `rank`. A copy writes the
insertions it carries in the same `(at, side, rank)` order as the root.
An insertion whose offset lies outside the copied range is written at
the nearer end of the range (it is **clamped**), and only when the bytes
between its offset and that end are spaces and tabs, none in a comment
or literal. Otherwise (a token, a comment or part of one, part of a
literal, a line ending or a splice lies there) the set is refused as
`Invalid`: the copy would write the run where the root does not, across
a line or into a comment or literal. Runs that meet, with only spaces
and tabs and no spelled text between them, are one run, whatever wrote
them: the file's own text, one copy, two adjacent copies, a copy and
the text around it, at any depth. The spaces and tabs between the runs
move after it. Its insertions keep the order they were written in,
except within one **source gap**: insertions of one file whose offsets
have only spaces and tabs between them in that file (the root writes
them as one run). Each stretch of insertions of one source gap is
written in the claims' `(at, side, rank)` order, since copies can split
a gap and the root writes all of it in that order. Insertions of
different gaps (insertions of two files are always of different gaps)
meet only because the copies' layout puts them side by side, as in an
exchange `[copy(b), copy(a)]` or a duplicate `[copy(a), copy(a)]`; each
copy writes its own as the root of the rearranged file would, so they
keep the copies' order. One insertion reached twice (a duplicate)
keeps both places.

*Context.* A run of insertions is written as code, on lines of its own.
Apply lexes the post-image (and each insertion's own text, when a copy
in it carries insertions) without its runs, under both trigraph
readings and both splice readings (§4.2: the wide one only matters where
the text holds a `\n\r` or a NUL), and refuses the set as `Invalid` when, under
any reading, a run would land:

- inside a preprocessing directive after its first byte, its
  continuation lines included;
- strictly inside a comment, a literal (raw string literals and
  prefixed literals included, each with its prefix and its ud-suffix)
  or a token. There is no exception for
  Kiln's `>` splits. A run right after one of the leading `>`s of a
  `>>`, `>=` or `>>=` of the post-image is refused with its own cause,
  whatever the source says there and wherever its bytes came from,
  even when the bound token ends or starts at the split (§4.2 allows
  that cut in the source). Kiln splits such a punctuator only when its
  `>` closes a template argument list. Whether it does is decided by a
  parse of the post-image, which apply does not make, and any change in
  the set can alter it: an edit on the same line, a declaration edited
  on another line or in another file (a variable template made a
  variable), or insertions alone (a wrap that shadows the template's
  name). Then the `<` before the split is a less-than, and an operand
  inserted at the split makes an image that compiles with another
  meaning: `c<n>>1` with `0` inserted reads `c < n > 0 > 1`, where the
  edits alone read `c < n >> 1`. No rule over a window of tokens can
  see such a change (fix round 8 of `spec/landed/edits/WP-174.md`, which
  drops the exemption that rounds 5 to 7 made). A run that touches the
  punctuator's edge without being inside it (before the `>>` or after
  it) is not refused by this rule, nor is a run at a source split that
  the edits undo, so that the post-image has no such punctuator there
  (the second `>` rewritten ` >`). No insertion of the namespace
  migration is bound at a `>` split
  (`docs/design/09-namespace-migration.md` §5.1, M3 and M4, and §5.4:
  its insertions are the wrap halves around runs of namespace members,
  bound at members' first and last tokens, braces and directive ends);
- at the end of a comment, a literal or a directive that holds the
  bound token of one of its `after` insertions (a `//` comment, an
  unterminated literal, a directive at its line's end; a block comment
  or a literal before its closer), or where that token is cannot be
  told. The token would be commented out, quoted or in the directive,
  and the insertion's text would not be.

An `after` insertion whose bound token is before such an element, with
the element in its gap (`int a; // c` and the insertion after the
comment, bound to `;`), and a `before` insertion are not refused for an
element that ends where the run lands. The bound token's place is
known when it is in the file's own text where the run is written;
copies and other edits between them are measured by what they write.

*Lines.* Each insertion is written as three parts: the leading `[ \t]*`
of its bound token's line (lines end at `\n`), its text, and that line's
line ending (`\r\n` when the line ends in one, else `\n`). Apply decides
the line structure around each run of insertions once, over the
file's whole post-image, after every copy is expanded. So a run is
written the same way whether the file's own text reaches it or a copy
does, at any depth and cut anywhere. For each run, in order:

- The `[ \t]*` that ends the post-image line before the run moves after
  the run, unless spelled text lies in it. This happens after code too.
  If code is left on that line, the first insertion's line ending is
  written before the run.
- A line splice is open when the bytes written so far, after at most one
  line ending (`\n`, `\r`, `\r\n` or `\n\r`), end in `\` or `??/`
  followed by `[ \t\f\v]*`. Clang and Kiln read the spaced form as a
  splice, and `??/` counts whether or not trigraphs are on. A splice
  can be open before the run, or after an insertion's line ending,
  including one the insertion's own text opens. Then the line ending is
  written again, at most twice, so the next insertion, or the text after
  the run, starts a logical line of its own.
- The last insertion's line ending is left out in one case. The run
  follows code on its line, the next post-image byte after `[ \t]*` is
  a line ending (or the end of an insertion that contains the run), and
  no splice is open. In every other case it is written, so the text after the run
  starts a line of its own. This includes the text after a lone
  insertion, or after a run's last insertion, whose text ends in a
  splice: an extra line ending closes the splice, and the set is not
  refused.
- When that line ending is written after a run that followed code, the
  text after the run starts a line it did not start before. If that
  text, under either trigraph reading, begins a directive (`#`, `%:` or
  `??=`, as in `IGN(a # b)`, or an `import`, `export import`, `module`
  or `export module` line), the set is refused as `Invalid`: the text
  would become a directive. (An insertion's own text is its claim's,
  and may begin one.)

The root path and every copy path write byte-identical post-images
around every insertion; no shape is an exception. A copy of exactly
the bytes it replaces (an identity copy, at any depth, cut anywhere)
writes the same bytes as the root, or the set is refused at the root
too, or the copy's range or offset clamps an insertion across more than
spaces and tabs (the clamp rule above). A run inside a `>>`, `>=` or
`>>=` is refused at the root and through every copy alike (the context
rule above). A copy that rearranges
the file writes what the root writes on the file rearranged, up to
indentation and line endings: each carried insertion moved with its
bound token, clamped to the copy's edges, in the order above. The
tokens are the same; the white space may not be, because a carried
insertion keeps the indentation and line ending of its bound token's
line in the source (*Lines* above), where the rearranged root would
take those of the line the token is on after the rearrangement. A shape where a copy could not write those bytes is
refused (the clamp rule and the context rule above). Apart from the
directive and context rules above, no shape is refused for its line
structure.
Every `spelled` piece (or keyed `identifier` piece) inside an
insertion produces an `Obligation` in `Overlay.spellings` at its exact
post-image byte range, identical to one in a replacement (`verify.md` §10).

1. Read every file that has an edit or is copied from, at its real path.
   If one cannot be read, or its size or content digest is not the
   `FileRef`'s, apply fails with `stale_file` naming the path. Nothing is
   published.
2. Check the set: the invariants of §6.1; no edit draws on itself
   through any chain (§5.4); every edit is effective (§5.5). A set that
   fails is `Invalid`: reduce made none such, and an edit set given by
   hand (§10.2) is not trusted to be one.
3. Compute each file's post-image as above. Bytes outside the outermost
   edits are copied. No byte is added, removed or recoded: a byte-order
   mark, the line endings, a missing final newline and invalid UTF-8 all
   pass through. The length of every expansion is computed before any is
   built; a post-image of more than 2^31 bytes fails apply with
   `too_large` naming the path (copies can multiply text). Expansions are
   built in an order in which each is built after those it draws on, with
   no recursion on the call stack.
4. Each post-image is published as a **blob**: a file of exactly those
   bytes, named by their content digest (§10.4).
5. **Obligations.** Each time the text of a spelled piece, or of an
   identifier piece with a key, is written into a post-image, at its
   edit's own place or in a copy that carries the edit, that is one
   obligation: the file, the byte range of the text in the post-image,
   and the piece's `key` (`api.md` §7.6 rule 4). The same piece carried
   to three places gives three. An identifier piece without a key, or a
   dependent piece (whose check comes from `Declared.tokens`, §6.2),
   gives none.

```
Overlay := edits:     digest                  the edit set id
           files:     list<OverlayFile>       sorted by path, no two equal; not empty
           spellings: list<Obligation>        verify.md §10.1; sorted by (file, lo, hi, key), no two equal
           heads:     list<HeadObligation>    verify.md §10.1 (WP-385); section 2, present only when not empty

OverlayFile := path:  path                    real path: canonical, not `/` (§2.1)
               pre:   Content
               post:  Content
               spans: list<Span>              version 2 only (WP-188): strictly ascending and disjoint in both coordinates

Span := pre_lo: uv, pre_hi: uv, post_lo: uv, post_hi: uv   pre_lo <= pre_hi <= pre.size, post_lo <= post_hi <= post.size, not empty in both

Content := size: uv, content: digest
```

Kind `OVLY`, version 1 or 2, deterministic, one required section `overlay`
(id 1). The **overlay id** is the container's content id. A writer writes
version 2 iff at least one file carries a `Span` (as `slip_apply` does for
every applied edit, one span per landed top-level edit — the edit's own
pre/post byte ranges, never a minimised diff; a multi-piece edit therefore
produces one span covering all its pieces and is never markable by G-str;
WP-188; with insertions, each batch of insertions at one offset is one span
too, its `pre` empty or the `[ \t]*` its run moves after it, and edits and
batches whose runs meet, or that the moved white space reaches, are one span;
WP-174), and version 1 otherwise (preserving version 1 bytes and content ids). Invariants, checked in this order, each over
its whole list: `files` not empty; every `path` canonical
(`transform::is_canonical`); `files` strictly ascending by path; a version 1
container has no span and a version 2 container has at least one span; every
span's `pre_lo <= pre_hi <= pre.size`, `post_lo <= post_hi <= post.size`, not
empty in both coordinates (`pre_lo < pre_hi || post_lo < post_hi`), and spans
of each file strictly ascending and disjoint in both coordinates; `spellings`
strictly ascending; each `file` an index of `files`; `lo < hi <= post.size`;
then the head obligations' (`spec/landed/verify/WP-385.md` §2: a critical
section `heads`, id 2, written only when not empty, so an overlay without one
keeps its bytes and content id).

**Span guard (trusted base, WP-188).** `slip_model`'s reader checks structural
span invariants only; the verify job checks the spans against the pre and post
bytes for every loaded file of a version 2 overlay (`verify.md` §5.3): outside
the spans `pre` and `post` must be byte-for-byte equal gap by gap and end with
equal remaining tails, else `unverifiable` with reason
`overlay: spans do not match the contents`. A version 1 overlay and the tree
form carry no span, and G-str fails closed (does nothing).

An overlay replaces the content of existing files. It creates and removes
none (later versions). A file whose edits leave its bytes as they were is
an entry all the same, with `post` equal to `pre`: an obligation may name
it. The patch and the write skip such a file.

**One name per file.** Two entries of an overlay that are one file (the
same device and inode, `stat`) are refused where the overlay is made:
by reduce, over every file of its edit set, before the edit set is
published, and by the builder (`slip_apply::build_into`), before its
sink is called. It is an `Input` error, status 3, naming both paths;
nothing is written to the store. The front end matches an entry to a
file by identity, so two entries of one file would give it two
post-images. A path that finds nothing is not looked at here (apply
refuses it, `stale_file`). The write's refusal of a file with more than
one hard link (§7.3 step 1) stays: it also covers a link whose other
name is outside the overlay, and one made after the overlay.

**Parsing through an overlay.** The front end is given the overlay's
files and blobs ([KF2](../docs/requests/KF2-overlay-and-file-identity.md)).
Every read of a file the overlay names yields the post-image bytes, by
whatever spelling the file is reached; every other read goes to the file
system. An overlay's paths are absolute only: a relative one is refused
(it would resolve against the process's directory, not the command's).
An entry is matched to the file a unit reads by the file's identity, not
by its path text; a consumer asks the parse which of its files were
overlaid (`slip_kiln::Unit::overlaid`) rather than matching an input to
an entry by path. Both are spelled as on disk (§2.1, "One spelling"). The post-image has the pre-image's paths,
so a subject path (`digest.md` §11) is the file's real path in both
images. The verify job
through an overlay is `verify.md` §5.1, "The overlay form".

### 7.2 The patch

`--patch <file>` writes the overlay as a unified diff, a function of the
overlay and the pre-image bytes:

- One file section per overlay file whose `post` differs from its `pre`,
  in path order: `--- <path>` and
  `+++ <path>`, then hunks with three lines of context, hunks merged when
  their context touches or overlaps.
- `<path>` is the real path, or, under `--relative-to <dir>`, the path
  relative to that directory's real path (an overlay file outside it is a
  usage error). Paths are written as their bytes; a name with a space
  is ended by a tab, and one with a tab, `\r` or `\n`, starting with
  `"`, or starting or ending with a space (GNU `patch` drops it) cannot
  be written and is refused before anything is
  (`spec/landed/edits/WP-063.md` §3).
- A line ends at `\n`. A `\r` before it is part of the line. A last line
  without `\n` is followed by `\ No newline at end of file`. Bytes are
  copied as they are.
- A patch is something the user applies, so it never carries what
  `--write` would refuse by path: before anything is written, every
  file the patch would hold must be spelled as on disk and owned (§2.1,
  `not_canonical`, `stale_file` for a path that finds nothing,
  `not_owned`, §7.3 step 1), and its bytes must be the
  `pre` image (`stale_file`). A refusal writes no patch (§10.5:
  status 1).

`patch -p0` applied to the pre-image must give the post-image byte for
byte, for every file whose lines `patch` can represent; the test of
"Tests" is that property. (For relative names; absolute names apply
with `-p1` from `/`, since `patch` and `git apply` refuse absolute
names.)

Which lines are matched only changes the patch's size, never what it
does. The search is bounded per region of unmatched lines (between
unique lines, `spec/landed/edits/WP-063.md` §3): at most `MYERS_WORK` =
2^26 cells of work (edit distance times lines) and at most `MYERS_CELLS`
= 2^22 cells of memory (32 MiB: the frontier and the rows kept to trace
the script back). A region that would pass either is written as removed
and added whole. So the patch of one file holds at most 32 MiB beyond
its two images.

### 7.3 Writing the tree

`--write` replaces the pre-image files by the post-image. It is permitted
only by a result whose state allows it (§8.5), and it is all or nothing.
The **staged name** of an overlay file is, in the file's own directory,
`.<file name>.slip-<the first 16 hexadecimal digits of the overlay id>`.

1. **Check.** For every overlay file whose `post` differs from its `pre`
   (the others take no part in the write): it is owned (§2.1), it is a regular
   file with one hard link, its owner's write bit is set, its directory is
   writable, nothing has its staged name, and its bytes have the `pre`
   size and digest. First, for every file, its spelling (§2.1, "One
   spelling": a path that finds nothing is `stale_file` here), then its
   ownership, then the rest. Any failure refuses the
   write (`not_canonical`, `not_owned`, `not_regular`, `hard_linked`,
   `read_only`, `not_writable`, `staged_exists`, `stale_file`) and
   nothing is touched. A store with an
   unfinished write is refused first, and an ownership that is not valid
   (§2.1: an entry not a canonical absolute path, none owned) is
   `Invalid`. A file whose owner write bit is clear (a file not opened for
   edit in Perforce, a file protected on purpose) is not replaced.
2. **Journal.** The pre-image bytes of every file are published as blobs.
   Then `<store>/write.journal` is published:

   ```
   Journal     := overlay: digest, files: list<JournalFile>      in path order
   JournalFile := path: path, staged: bytes, pre: Content, post: Content
   ```

   one record in the encoding of `model.md` §2, in a container of kind
   `JRNL`, version 1 (`model.md` §5), whose first 34 bytes are the
   **head**:

   ```
   0..8    53 4C 49 50 1A 0A 00 00     the container's magic
   8..12   "JRNL"                      kind
   12..16  01 00 00 00                 version 1, u32le
   16..18  01 10                       section 1 (required), its payload 16 bytes
   18..26  total: u64le                the length of the whole file, in bytes
   26..34  check                       the first 8 bytes of the content digest
                                       (model.md §3) of bytes 0..26
   34..    02 <uv length> <record>     section 2 (required): the record
           00 <trailer>                the end byte; the content digest of all before it
   ```

   so that its length (the head's, under a check of its own) and its
   digest (the trailer) are in it; it is not addressed by content and
   never leaves the store.
   The publish is exclusive: it fails if a journal exists, which is the
   unfinished-write refusal (two writes on one store cannot both
   proceed). It creates `write.journal` exclusively, writes it, syncs
   it and the store's directory (`exec.md` §2.1 "The journal"), and
   returns only then: nothing of the tree is touched before (step 3
   comes after it).

   What `write.journal`'s bytes are, every case, in this order:
   - shorter than the head (34 bytes) and a prefix of a head this Slip
     writes as far as its fixed bytes go (every byte present of the
     magic, `JRNL`, the version `01 00 00 00` and the framing `01 10`
     matches; the bytes of the total and the check cannot be judged; an
     empty file is such a prefix), or at least a head long and shorter
     than the total its head declares: **interrupted**. The publish
     syncs the whole file before it returns, so the file was cut short
     by a crash before step 3: no file of the tree was touched.
   - shorter than the head and not such a prefix (a short file this
     Slip did not write): **malformed**.
   - otherwise **malformed** (refused, kept, and no message says that
     nothing was touched): a head whose magic or kind is not a
     journal's, whose section framing is not `01 10`, or whose check
     does not match bytes 0..26 (so no damage to the head, a flipped bit
     of the total among it, makes a whole journal read as a short one);
     a version other than 1; bytes after the declared total; a container
     that fails `model.md` §5 rule 5 (its trailer, its framing, a
     critical section unknown); a record that does not decode or breaks
     a rule of the reader.
   - else **whole**.

   A journal at its declared length with damage anywhere is malformed,
   not interrupted: a crash cannot make it (the publish never writes
   past what it syncs), but a bad sector, a bad read or a power loss
   that zeroed its tail can (§10.4).
3. **Stage.** For every file, in path order: the post-image blob is
   copied to the staged name (created exclusively, with the original's
   permission bits) and synced.
4. **Check again** as in step 1, except that the staged files exist and
   must be what step 3 wrote (else `stale_file` naming the staged file),
   with the original's owner and group (else `owner_changed`: the rename
   would change them; a create by another user, or in a setgid directory
   whose group is not the file's, gives a file of another owner or
   group). A failure removes the staged files and the journal; nothing
   was replaced.
5. **Commit.** Each staged file is renamed over its original, in path
   order, each just after a re-check of its two names, and the
   directories are synced. Then the journal is removed. The re-check
   `lstat`s the file and its staged file (and checks the directory's
   real path) and compares device, size, modification and change time
   (with nanoseconds) and inode with what step 4 saw; any difference
   refuses
   the write, which is rolled back as for any failure of this step, and
   the refusal names the file. It catches a save by replace-and-rename
   and any in-place write that changes the size or advances the times
   between step 4 and the rename (an editor or a build step saving the
   file): without it, the rename would overwrite the save. It cannot
   catch a write within the times' granularity of step 4's `lstat` (on
   common file systems, under a millisecond), nor a writer that restores
   the times. A file changed so before the rollback's re-check of it is
   reported by the rollback and kept, with the journal (the rollback is
   the restore of `recover`, below).
   One exception: when step 4's times both have a nanosecond part, a
   different inode number alone is not a difference. Some volumes
   (FUSE-backed host mounts) give a file a new inode number on a later
   lookup after it or its directory was renamed; a replacement of the
   same size with the same modification and change time to the
   nanosecond is not realistic (the change time cannot be set). With
   coarse times (a zero nanosecond part) the inode is compared, as it is
   then the one field that tells a same-size replacement.

   **Decided (2026-11-23): the window before each rename stays a
   documented limit.** `write` checks a path and then renames by path;
   std has no `openat`/`renameat` on an opened directory, so between a
   file's re-check and its rename (two `lstat`s and a `canonicalize`) a
   concurrent writer of the tree can still change the file within the
   times' granularity, or replace a directory on the path by a symbolic
   link, which the rename would follow (possibly out of the owned tree).
   Safe directory-relative operations exist (`rustix`, `cap-std`); the
   operator decided against the dependency because Slip is an
   interactive tool run on a tree its user controls. What holds
   regardless: every file is at every moment wholly its old or wholly
   its new bytes, and the journal rolls the write back.

From step 2 on, a failure that the command cannot undo, or an
interruption, leaves a journal, and the journal names every file the
write may have created. Every Slip command that opens the store
exclusively finds it and refuses to run (`Input`: the store has an
unfinished write). `slip apply --recover` finishes it. An interrupted
journal (step 2) is removed, durably, and `--recover` says so and why
(`recovered: the write was interrupted before any file was touched
(the journal is <n> bytes, shorter than …); the journal is removed`,
status 0); nothing else is read or touched. A malformed journal is
refused (`Input`, naming `write.journal` and saying it is damaged, not
cut short, and kept), and nothing is touched (§10.4).
`--write` refuses a store with an interrupted journal as it refuses any
journal. Otherwise the journal must be exactly the one a
write of the overlay it names publishes (the same files, `pre` and
`post` images and staged names), or it is refused (`Input`) before
anything is touched, and kept: a journal naming a file its overlay does
not change would have recovery write a blob over a file no write
replaced. It is given the ownership the write was given (that of the
request of the overlay's edit set). An entry of that ownership that no
longer exists or is no longer spelled as on disk (§2.1; a read-only
directory removed or renamed since the write) is refused (`Input`,
status 3) before anything is touched, and the journal is kept: the line
names the entry and says that the write ends when the entry exists again,
spelled as the request records it, and `--recover` is run again (every
other command that opens the store exclusively is refused meanwhile). A
journal naming a path not spelled
as on disk (§2.1) is refused (`not_canonical`), and one naming a path
that ownership does not own (outside it, or under a `readonly` entry)
is refused (`journal_not_owned`), before anything is touched, and kept.
Otherwise,
for each file, first its `lstat` and the real path of its directory: a
file that is missing, not a regular file, or under a directory that is
a link is reported, and nothing is removed under it. Then its bytes: a
file with the `pre` digest is left (its staged name removed); a file
with the `post` digest is restored from its pre-image blob, written to
the staged name and renamed over the file just after a re-check of the
file as in step 5 (device, inode, size, modification and change time,
against the `lstat` before the read); a file that changed since is
reported and kept, its staged file (the pre-image) left beside it; any
other content is reported and left. The journal is removed if no file
was reported. A change between that re-check and the rename is the
window of step 5. So a file is
at every moment wholly the pre-image or wholly the post-image, and an
interrupted write returns to the pre-image.

Staged names are reserved for Slip inside an owned tree: `recover` may
remove a file it finds at one.

What is kept of a replaced file: its bytes, and its permission bits
(all twelve). Not kept: owner and group beyond the check of step 4
(the write is refused rather than changing them), extended attributes,
ACLs, and timestamps (a replaced or restored file has the current time).

A symbolic link that names an overlay file is not touched: the file at
the real path is replaced. A file is never written outside the owned set.

### 7.4 Interface

`slip_apply` (depends on `slip_model` only):

```rust
pub trait Files {                                   // the pre-image; the file system, or a map in tests
    fn read(&self, path: &[u8]) -> std::io::Result<Vec<u8>>;
}
pub struct Built { pub overlay: Overlay, pub blobs: Vec<(Digest, Vec<u8>)> }   // post-image bytes, in overlay order
pub enum ApplyError { StaleFile(Vec<u8>), TooLarge(Vec<u8>), NotAccepted, Invalid(String), Io(Vec<u8>, String) }

/// Disjoint replacements of one buffer, ascending: the last step of §7.1 for one file.
pub fn splice(pre: &[u8], edits: &[(u64, u64, &[u8])]) -> Result<Vec<u8>, ApplyError>;
/// §7.1 steps 2 and 3 without the files' bytes: for each edit of the set, the length of its
/// expansion, or `Invalid` (a cycle, an edit that is not effective) or `TooLarge`.
pub fn plan(set: &EditSet) -> Result<Vec<u64>, ApplyError>;
pub fn build(set: &EditSet, set_id: Digest, files: &dyn Files) -> Result<Built, ApplyError>;
pub fn patch(overlay: &Overlay, pre: &dyn Files, post: &dyn Fn(Digest) -> std::io::Result<Vec<u8>>,
             relative_to: Option<&[u8]>, out: &mut dyn std::io::Write) -> Result<(), ApplyError>;
```

`build` holds, at a time, one file's pre- and post-image and the
pre-images of the files that file's edits copy from, when given a sink
instead of collecting (`build_into`, same contract). An edit set without
copies costs what a splice costs.

The write of §7.3 is over traits for the tree, the blobs and the journal,
so that a failure at every operation of steps 1 to 5 is tested:

```rust
pub struct Stat { pub regular: bool, pub links: u64, pub mode: u32, pub dir_writable: bool,
                  pub uid: u32, pub gid: u32, pub dev: u64, pub ino: u64, pub size: u64,
                  pub mtime: (i64, i64), pub ctime: (i64, i64) }           // times: seconds, nanoseconds
pub trait Tree {
    fn stat(&self, path: &[u8]) -> std::io::Result<Option<Stat>>;           // None: no such file
    fn read(&self, path: &[u8]) -> std::io::Result<Vec<u8>>;
    fn create(&self, path: &[u8], mode: u32, bytes: &[u8]) -> std::io::Result<()>;   // exclusive, written and synced
    fn rename(&self, from: &[u8], to: &[u8]) -> std::io::Result<()>;
    fn remove(&self, path: &[u8]) -> std::io::Result<()>;
    fn sync_dir(&self, dir: &[u8]) -> std::io::Result<()>;
}
pub trait Blobs {
    fn get(&self, id: Digest) -> std::io::Result<Vec<u8>>;
    fn put(&self, bytes: &[u8]) -> std::io::Result<Digest>;
}
pub trait JournalStore {
    fn publish(&self, bytes: &[u8]) -> std::io::Result<()>;              // atomic, durable; AlreadyExists if one exists
    fn read(&self) -> std::io::Result<Option<Vec<u8>>>;
    fn remove(&self) -> std::io::Result<()>;
}
pub enum Refused { NotOwned(Vec<u8>), HardLinked(Vec<u8>), NotWritable(Vec<u8>), StaleFile(Vec<u8>),
                   NotRegular(Vec<u8>), StagedExists(Vec<u8>), ReadOnly(Vec<u8>), OwnerChanged(Vec<u8>),
                   JournalNotOwned(Vec<u8>) }
pub enum WriteError { Refused(Refused), Io { path: Vec<u8>, message: String, journal_left: bool }, Journal(String),
                      Invalid(String) }   // the overlay or the ownership is malformed, or the id is wrong
pub struct Recovered { pub restored: Vec<Vec<u8>>, pub left: Vec<Vec<u8>>, pub reported: Vec<Vec<u8>>,
                       pub interrupted: Option<String> }   // an interrupted journal (§7.3 step 2), removed,
                                                           // with the reason; nothing else done

pub fn write(overlay: &Overlay, overlay_id: Digest, ownership: &Ownership,
             tree: &dyn Tree, blobs: &dyn Blobs, journal: &dyn JournalStore) -> Result<u64, WriteError>;
pub fn recover(ownership: &Ownership, tree: &dyn Tree, blobs: &dyn Blobs, journal: &dyn JournalStore)
    -> Result<Option<Recovered>, WriteError>;   // the ownership the write was given
/// Removes the journal if it is interrupted (§7.3 step 2): the reason. A whole journal, or none:
/// `None`, nothing done; a malformed one: `Journal`, kept.
pub fn discard_interrupted(journal: &dyn JournalStore) -> Result<Option<String>, WriteError>;
// slip_apply::journal
pub enum Read { Whole(Journal), Interrupted(String) }   // the reason, for a message
impl Journal { pub fn read(bytes: &[u8]) -> Result<Read, String>; }   // Err: malformed, refused and kept
```

`write` returns the number of files replaced; `recover` returns `None`
when there is no journal. The order of operations, what an interruption
at each leaves, and what depends on the file system are
`spec/landed/edits/WP-063.md` §5.

## 8. The verify loop

One **run** of a transform over a plan is one **round** `r`: the map phase
writes `shards/<plan>/map.<r>/`, the verify phase `verify.<r>/`. `r` is one
more than the greatest round the plan has taken, and at least 1: a
round is taken by a shard directory of either phase or a transform run
record (§10.6; `exec.md` §2 says which names count). Round 0 is never a
transform's: it is `slip parse`'s, and that of the pre shards of `slip
verify`. A round number is not reused while anything of a later round
remains, and `slip verify` does not take a round of a transform's run
(`exec.md` §8.7). A round is one application of edits (`verify.md` §3);
multi-pass composition of edit sets and images is §8.7 (M4).

### 8.1 Steps

| Step | Does | Parallel |
|---|---|---|
| map | per observer: parse, digest (`digest.md`), run the transform (§9, or a run of `api.md` §2.4); shard with `inputs`, `digests`, `edits` | yes |
| reduce | §5: the edit set and the declared changes | first level |
| apply | §7.1: the overlay and its obligations | no |
| verify | per observer: parse through the overlay with the declared rules, compare, count rule use, check spellings (`verify.md` §5, §9, §10) | yes |
| scan | §8.4: residue | per file |
| conclude | §8.5: the result | no |

The digests of a map shard are the pre-image's and do not depend on the
transform: the walk runs first and its output is complete before the
transform is entered.

A refused edit set ends the run after reduce: there is no overlay, no
verify phase, and the result's state is `refused`.

### 8.2 Which observers are parsed again

The verify phase **selects** the run's selected observers whose map
shard of the round is `ok`; those are the observers `verify.md` §7 gives
a state. (An unparsed observer is counted by the result, §8.5, and has no
state there.) An observer whose run of the transform failed (§4.6) is
selected like any other.

Every one of them gets a verify job when the declared rules are not
empty. The post-image of an observer that read no overlay file is its
pre-image, and its own verdict is not in doubt; the job is there for the
agreement check (`verify.md` §9), which needs to know, from trusted code,
whether that observer has an entity a rule renames. With no rules, an
observer that read no overlay file is `unchanged` and gets no job
(`verify.md` §5.5).

With rules, the trusted base decides such an observer's state by
**Rule U** (`verify.md` §5.5): the coordinator gives the report, with
the job's shard, the observer's map shard from the same read that gave
the content id its verdict is checked against
(`Report::add_unchanged_with_job_at`), and the report makes it
`unchanged` when the identity check below holds of that map shard, the
job's verdict is `verified` or `mismatch`, and no rule matched a key of
the observer (no `Use` of its `rule_use` with `via` other than 0). The
job's sections are folded as for its own verdict; only the comparison's
verdict is replaced. An observer in which a rule matched a key keeps
its comparison's verdict: an identical image can hold an owned entity
that already had the new name, which is not stale and which only the
comparison sees (`verify.md` §5.5, the counterexample).

An observer **read** an overlay file if some path in the `inputs` of its
map shard is the file: the overlay's path itself, or else a path that
is the same file by identity (device and inode, links followed: a hard
link, another spelling on a case-insensitive volume), as §7.1 matches
an entry to the file a unit reads. The coordinator looks each distinct
path up once a run. An input it cannot look up, or an overlay file it
cannot, is taken as read: the observer gets a job, which reads its
files itself. The trusted base does not take the coordinator's choice
for `unchanged`: it is given the identities found, by path, and refuses
`unchanged` (the observer is `failed`; under Rule U, it keeps its job's
verdict) when one of the observer's inputs or one of the overlay's files
has none, or when an input has the identity of an overlay file. An
overlay creates no file (§7.1): an overlay file with no identity is a
path that finds nothing, which a lookup that failed in the pre-image
(an `#include` or `__has_include` probed and not found) could find in
the post-image, so then no observer is unchanged (`verify.md` §5.5 (b)).
In a migration, an entry whose `post` is its `pre` edits nothing, and the
response files of the command are inputs too
(`spec/landed/migrate/WP-623.md` §2).

("Open questions": a trusted filter of keys in the map shard would let
most observers that read no overlay file skip the job.)

### 8.3 The verify job

The job of `verify.md` §5 with an image of the overlay form. Its `post`
(`exec.md` §5.2) is

```
Post { pre: r, declared: <id of the DECL container>, image: overlay(<overlay id>) }
```

so the pre shard is the map shard of the run's own round, and the worker
reads the declared changes, the overlay and its blobs from the store.
`verify.md` says the rest: the loading of blobs and guards O1 and O2
(§5.1, §5.3), the `binding` and `rule_use` sections (§9.1), the
`spellings` section (§10.4). The phase's report is `verify.md` §7.1 with
the additions of §9.4 and §10.5.

### 8.4 Residue

Verification covers what the planned observers compile. The **residue** is
the text that spells the old name and that no observer accounted for. It
is found by a scan that is not part of the trusted base and changes no
verdict; it says where verification did not look.

The scan reads, raw-lexed with Kiln's lexer (no preprocessing):

- every owned file that is in the `inputs` of some `ok` map shard, and
- every regular file under an owned directory entry whose name ends in one
  of `.h .hh .hpp .hxx .h++ .c .cc .cpp .cxx .c++ .ipp .tcc .inc .def`
  (`--residue-ext` replaces the list; directories are walked in byte
  order of names, symbolic links are not followed).

For a rename, each identifier token whose spelling is the old name is one
of:

| The token | Is |
|---|---|
| covered by an edit | edited |
| covered by a `kept` range | not residue: some observer resolved it to something else |
| covered by an `unresolved` range, or by a refusal | residue `dependent`, or already reported |
| in a file some observer read, covered by nothing | residue `not_compiled`: an excluded conditional group, an argument never substituted, a macro definition |
| in a file no observer read | residue `not_planned` |

A comment or a string or character literal that contains the old name as
a whole word (not preceded or followed by an identifier character) is a
**mention**. Mentions are listed and never change the state.

Beside the scan, the run adds one entry per declared dependent token
that no observer instantiates (WP-294; `spec/digest.md` §8.2, "Homes
and cover"; the WP-154 ruling of §6.7): an entry of the token without a
row in its observer that no other `verified` observer vouches for the
same copy (the same unit key, digest and ordinal). The edit is written;
the entry is category `dependent` with `reasons` `not_instantiated` (1)
alone, at the site of the edit the token landed from (in the pre-image),
and the report shows it as `residue dependent: <file>:<line>:<column>
(not_instantiated)`. It makes the state `verified_with_residue`
(§8.5 row 5) and is otherwise a **label**, as a mention is: it does not
need `--allow-residue`, and alone it leaves the exit status 0.

**Places no build compiles** (WP-947). The tool answers for the builds the compilation database gives, and for nothing else. When the
plan left out no compile of its database, all of it is selected (a whole
run, `migrate.md` §1.1), and `--strict-residue` is not given, the readers of
the run are every build there is. A place that none of them received, and that
every reader of its file classed (below), is compiled in no build: it does
not stop `rename`'s `--write` or `--patch`; it is left as written, and
listed. `rename` edits and judges what the given commands compile: a
database of the build that compiles the place judges it as any other. A
place that one reader received, or that one did not class, stops them as
everywhere.

Each rename map job of an owned file classes every identifier token that
spells the old name and that no claim of the shard covers, from the
preprocessing record alone (`slip_kiln::uncovered`; section 70 of the shard, `model.md` §8).
Over every time the file was entered, the first that holds:

| Class | The record says |
|---|---|
| `received` | the parser received the token (also through a macro, or joined with nothing by `##`), and nothing was claimed there |
| none | nothing exact: the file has bytes that are not UTF-8, which Kiln replaces on loading (a byte-order mark is none); the walk is not closed (`Unrecorded`); or a directive that is not the preprocessor's own took the token or one made from it: what a `#pragma` or `_Pragma` names, no record says |
| `made_operand` | a token made by `#` or `##` was made from it |
| `dropped_argument` | each time, it is a token of an argument as written in the file, of an expansion that uses that argument nowhere. No macro of the unit has the old name |
| `other` | anything else: a group not entered, a condition, `#define`, `#undef`, `#include` or `#line`, a macro nobody expands, an argument handed on to another macro |

`rename` joins them after reduce (§5), over every reader of the file under
any of its names: a place is `received` when one reader says so; else not
classified when one reader has no class for it, or two saw different bytes;
else `made_operand` when one says so, `dropped_argument` when all do, and
`other`.

Every such place is left. With `--write-unjudged` (WP-962), and only
then, a `dropped_argument` place gets an edit of its own, the new name,
with the note `unjudged: compiled in no build` and no subject, when no
record of the file gives the old spelling to anything else: the set has no
`kept`, `unresolved` or refused range in the file, no reader has a
`received` place there, every reader read the same bytes, every selected
observer has an `ok` shard, and the file has one link. (In a file where
the old name is recorded nowhere, that holds.) Any other place is left
with the option too. The set with these edits is the run's edit set:
published, applied and verified whole like every other (§8.2). If the readers' records were wrong about such a place, the image
shows it, and the run is refused as for any edit.

A place left, and one edited so, is residue `not_compiled`: no observer
accounted for it. The write is permitted without `--allow-residue` when
every residue that is not a label is `not_planned` (a file no reader read) or a
`not_compiled` place of class `made_operand`, `dropped_argument` or
`other`, the set has no refusal, no pattern is unwitnessed and `unparsed` is 0; the state
stays `verified_with_residue` and the exit status is 0. A `dependent`,
`received` or not classified place, or any other reason, asks for its option as everywhere, for the
whole write. `apply` reads a stored result and has no such rule: it asks for
`--allow-residue`.

**What the scan does not find.** The scan lexes every file as C++26 (the
latest standard Kiln has) and decodes no literal or comment. So these
are never residue, and the result's report says so beside the residue
(that the scan found nothing there is no evidence that nothing is
there):

- a name formed by `##` or by any other macro (`a##b` mentions no `ab`);
- a name spelled with escapes in a literal (`"\x66oo"`, `"\u0066oo"`),
  or with a universal-character-name in a comment (`// caf\u00e9` is not
  `café`);
- a ud-suffix of a number (`12_foo` is one pp-number); that of a string
  or character literal is part of a mention;
- what a file's own, older standard lexes otherwise: trigraphs (`??/` is
  no line splice in C++26, so an identifier split by `??/` and a line end
  in a C++14 file is two identifiers), digit separators (`1'foo'; foo;`
  lexes as the pp-number `1'foo` and an unterminated character literal,
  so the second `foo` is a mention, not an identifier), and every other
  such difference;
- a header name (`#include <foo>`, `import <foo>;`, `__has_include(<foo>)`):
  a file name is no mention of an entity. A header name is lexed only on
  the line of its directive.

```
Residue := category: Category, file: path, lo: uv, hi: uv, line: uv, column: uv
           reasons: uv      version 3 (WP-154): bit 0 `not_instantiated` (1), bit 1 `outcome_only` (2), of `dependent`;
                            version 7 (WP-947): `made_operand` (4), `dropped_argument` (8), `other` (16), `unjudged` (32),
                            `received` (64), of `not_compiled`; else 0
Category := dependent = 0 | not_compiled = 1 | not_planned = 2 | mention = 3
```

sorted by `(file, lo)`, no two equal in that key; `file` a canonical
real path (`transform::is_canonical`, not `/`); line and column are 1-based, the
column in bytes. In version 2 of `RSLT`, `reasons` is absent and read as
0; in versions 3 to 6 it has no bit above bit 1 set and is 0 unless
`category` is `dependent`. In version 7 a `not_compiled` entry has none,
or exactly one of the bits 4, 8, 16 and 64, and 32 only beside 8: the place
was edited (`--write-unjudged`), and no build judged it.

The scan is made for a request of kind `rename`. A script has no old
name to scan for: its result has no residue, and what its run did not
examine is counted by `api.unresolved_spelling_matches` (`api.md` §6.5
rule 6), which the edit set sums (§6.3).

### 8.5 The result

Kind `RSLT`, version 2 to 7, deterministic. One required section `result`
(id 1). The **result id** is the content id. Version 2 (WP-111) added
`kept_via` to a stale pair and dropped `unchecked`; version 1 is refused,
`UnsupportedVersion` at offset 12 (JSON: `version`), as a version newer
than the reader's is: no reader of version 1 is kept before a release.
Version 3 (WP-154) adds `Residue.reasons` and `tokens: Tokens`; a writer
writes version 3 iff `tokens` is not empty or some `residue` entry has
`reasons != 0` (and `unwitnessed_patterns` is empty), else version 2, so
every result without dependent tokens, residue reasons, or unwitnessed
patterns keeps its version-2 bytes and content id. Version 4 (WP-189) adds
`unwitnessed_patterns: list<UnwitnessedPattern>` (residue `pattern_unwitnessed`,
`verify.md` §9.3); a writer writes version 4 iff `unwitnessed_patterns` is
not empty (so v2/v3 results remain byte-identical when empty). A reader
reads versions 2 and 3 as `unwitnessed_patterns` empty, refuses a version-3
container with neither `tokens` nor `reasons`, and refuses a version-4
container with empty `unwitnessed_patterns` or `state == verified`.
Version 5 (WP-284) adds the state `verified_by_outcome = 5`,
`Tally.by_outcome` and `run_reasons: list<RunReason>` (`verify.md` §7.4);
a writer writes version 5 iff `state` is `verified_by_outcome`, so every
other result keeps the bytes and content id of its version 2, 3 or 4. A
reader reads versions 2 to 4 as `by_outcome` 0 and `run_reasons` empty,
refuses a version-5 container whose state is not `verified_by_outcome`,
and one of a lower version whose state is.
Version 6 (WP-290) adds `limits: list<Limit>` (`verify.md` §7.4, §9.3:
section 44 of an observer when the declaration has no namespace rule);
a writer writes version 6 iff `limits` is not empty, so every result
without a limit (every result under a namespace rule among them) keeps
the bytes and content id of its version 2 to 5. A version-6 container
holds everything version 5 can (its state may be `verified_by_outcome`
or any other). A reader reads versions 2 to 5 as `limits` empty and
refuses a version-6 container with empty `limits`. A limit is no
reason: `permits` does not read it, and `apply` prints it (§10.5).
Version 7 (WP-947) adds the reasons of a `not_compiled` residue (§8.4); a
writer writes version 7 iff some `not_compiled` entry has `reasons != 0`,
so every other result keeps its bytes and content id. A version-7
container holds everything version 6 can, with `limits` empty or not. A
reader refuses a version-7 container without such an entry, and one of a
lower version with it.

```
Result := scheme:    uv               1
          plan:      digest
          round:     uv
          transform: digest           the request id
          edits:     digest           the edit set id
          declared:  opt<digest>      content id of the DECL container
          overlay:   opt<digest>
          state:     State
          partial:   bool             the run selected fewer observers than the plan has
          allow_unparsed: bool        the run was given --allow-unparsed
          verdict:   opt<RunVerdict>  the verify phase's verdict (verify.md §7, §9.3); absent if the
                                      phase did not run or did not finish
          tally:     Tally
          agreement: list<Stale>      verify.md §9.2; sorted by (rule, observer)
          unused:    list<uv>         indices of rules no observer reached an entity through
          spellings: Spellings        verify.md §10.3
          residue:   list<Residue>
          exempt:    list<KeyId>      Declared.changed, repeated here for the report
          tokens:    Tokens           version 3 (WP-154): folded dependent-token records
          unwitnessed_patterns: list<UnwitnessedPattern>  version 4 (WP-189): unwitnessed G-pat sites (verify.md §9.3)
          run_reasons: list<RunReason>  version 5 (WP-284): the run-wide reasons of verify.md §7.4, strictly
                                      ascending; permits needs it empty
          limits:    list<Limit>      version 6 (WP-290): what the run knowingly does not check (verify.md
                                      §7.4, §9.3); strictly ascending by (kind, observer); permits does not read it

Limit := kind: LimitKind, observer: digest,
         causes: list<str>, file: bytes, line: uv, column: uv   section 44 of the observer (model.md §8): causes
                                      non-empty, strictly ascending, each 1 to 4096 bytes; line 0 iff column 0
LimitKind := open_configuration = 0   verify.md §9.3

UnwitnessedPattern := key: KeyId, file: bytes, name: str, index: uv   strictly ascending by (key, index, file, name); name <= 4096 bytes

Tally := selected: uv, unparsed: uv, failed_runs: uv, error_reports: uv,
         verified: uv, unchanged: uv, mismatch: uv, not_parsed: uv, unverifiable: uv,
         never_parsed: uv, failed: uv,
         by_outcome: uv              version 5 (WP-284): the `mismatch` observers accepted by
                                     outcome (verify.md §7.4); 0 unless the state is verified_by_outcome

RunReason := no_observer = 0 | partial = 1 | stale = 2 | spelling = 3 | kept_rejected = 4
           | ownership_conflict = 5 | ownership_pending = 6 | pattern_premise_incomplete = 7
           | pattern_residue = 8          verify.md §7.4

RunVerdict := verified = 0 | not_verified = 1 | incomplete = 2

Stale := rule: uv, observer: digest, direct: uv, kept_via: uv     kept_via: WP-111 (verify.md §9.2)

Spellings := obligations: uv, passed: uv
             failed: list<FailedSpelling>     in the obligations' order
FailedSpelling := obligation: uv              its number: an index in the overlay's `spellings`, or past them a head obligation's member (verify.md §10.1)
                  why:        denotes_other = 0 | unseen = 1
                  observers:  uv
                  first:      opt<digest>     absent for `unseen`
                  found:      opt<KeyId>
                  name:       str

Tokens := tokens: list<TokenSummary>          strictly ascending by `token`
          failed: list<FailedTokenRow>        strictly ascending by (token, spec, spec_name, found, name)
TokenSummary := token: uv                     index into `Declared.tokens`
                read: uv, vouched: uv, covered: uv, not_instantiated: uv, outcome_only: uv
                reason: str                   empty iff `outcome_only == 0`
FailedTokenRow := token: uv, spec: opt<KeyId>, spec_name: str, found: opt<KeyId>, name: str
                  observers: uv               at least 1
                  first: digest               first observer in plan order

State := verified = 0 | verified_with_residue = 1 | not_verified = 2 | incomplete = 3 | refused = 4
       | verified_by_outcome = 5      version 5 (WP-284)
```

The seven states of `Tally` are those of `verify.md` §7, over the
observers the verify phase selected (§8.2); they add up to `selected`
less `unparsed`. `failed_runs` and `error_reports` are the counts of
`ok` shards with a failure and of joined reports of severity `error`
(§6). `verdict`, `agreement`, `unused`, `spellings` and `tokens` are
what the trusted run report computed (`slip_verify::run::Report`, `verify.md`
§9.5, §10.6); conclude copies them and decides none.

Invariants, checked in this order: `scheme` is 1; `agreement` strictly
ascending by `(rule, observer)`;
`unused` and `exempt` strictly ascending; `spellings.failed` strictly
ascending by `obligation`, and `passed` plus its length is `obligations`;
for each failed spelling, `observers` is 0 and `first` and `found` are
absent if it is `unseen`, and `observers` is not 0 and `first` is
present if it is `denotes_other`; every `residue` file canonical, then
`residue` strictly ascending by `(file, lo)`, then each entry's `lo <
hi`, `line` and `column` at least 1, `reasons` as §8.4 says for its
`category`; `overlay`, then `declared`, absent
iff `state` is `refused`, and a `refused` result has no `verdict` and a
tally of 0 in every field but `selected`, `unparsed`, `failed_runs` and
`error_reports`; `unparsed` at most `selected`; with a `verdict`, the
seven states add up to `selected` less `unparsed`, and without one each
of them is 0 (no verify phase finished, so no observer has a state);
every `agreement` entry's `direct` or `kept_via` not 0 (a stale pair,
`verify.md` §9.2); with the verdict `verified`, `agreement`,
`spellings.failed` and `tokens.failed` empty (`verify.md` §9.3); the
state the one rows 2 to 5 below give as far as the file decides them:
`verified` and `verified_with_residue` only with the verdict `verified`
and `unparsed` 0 or `allow_unparsed`; `verified_by_outcome` only with
the verdict `not_verified` and `unparsed` 0 or `allow_unparsed`;
`not_verified` only with the verdict `not_verified`; `incomplete` never with it, and with the verdict
`verified` only when `unparsed` is not 0 without `allow_unparsed`; a
`verified` result with no residue entry that is not a `mention` and
`failed_runs` and `error_reports` 0; then `tokens` (WP-154):
`tokens.tokens` strictly ascending by `token`, `vouched + covered <=
read`, `not_instantiated <= unvouched`, `outcome_only <= unvouched`, and
`not_instantiated + outcome_only >= unvouched` (where `unvouched = read -
(vouched + covered)`), `reason` empty iff `outcome_only == 0`, and when
`state` is `verified`, every entry has `read == vouched + covered`
(otherwise the run ends `verified_with_residue`). Row 4 keeps the state
`verified_by_outcome` when it has a `not_instantiated` label. In that
state an unvouched count requires that label in the residue and
`outcome_only == 0` for the token. The format checks the presence of
the label, since multiple landings can share one source edit.
`tokens.failed` is strictly ascending by `(token, spec, spec_name, found, name)` with
`observers >= 1` and each entry's `token` present in `tokens.tokens`;
and version 3 iff `tokens` is not empty or some `residue` has `reasons !=
0`; then (WP-284) `run_reasons` strictly ascending, `by_outcome` at most
`mismatch` and 0 unless the state is `verified_by_outcome`,
`run_reasons` empty below version 5, and version 5 iff the state is
`verified_by_outcome` (from version 5 up, `run_reasons` empty unless it
is); then (WP-290) `limits` empty below version 6 and not empty in
version 6, empty without a `verdict`, strictly ascending by `(kind,
observer)`, and each limit's causes, file and position as section 44's. The format checks nothing else: not a
residue's range against its file, nor whether a `verified_with_residue`
has a reason (a refusal is in the edit set), which is conclude's (below).
(The rows on failed spellings, on a residue's range, line and column, on
the tally, and on the verdict and the state are
`spec/landed/verify/WP-070.md` §1.)

The state is the first that applies:

1. `refused`: the edit set is refused.
2. `not_verified`: the verdict is `not_verified`: some observer is
   `mismatch` or `not_parsed`, or is stale for a rule, or some spelling
   obligation failed or was seen by no observer (`verify.md` §9.3); and
   the run is not accepted by outcome (`verify.md` §7.4, WP-284).
3. `incomplete`: the verdict is `incomplete` or absent (the run was
   cancelled); or `unparsed` is not 0 and the run was not given
   `--allow-unparsed` (`not_verified` instead for a run accepted by
   outcome: its verdict). (The temporary condition on unchecked namespace
   rules was removed by WP-111: a namespace rule is checked by §9.2's
   counts.)
4. `verified_by_outcome` (WP-284): the verdict is `not_verified` and the
   run is accepted by outcome (`verify.md` §7.4), with or without the
   reasons of row 5, which `--write` reads as for row 5.
5. `verified_with_residue`: everything that was applied is verified, and
   something that was asked or found was not done: the residue has an
   entry that is not a `mention` (a token `not_instantiated`, §8.4,
   included); or the edit set has a refusal (a group was rejected); or
   `failed_runs` or `error_reports` is not 0.
6. `verified`.

Accepted by outcome is the acceptance of every consumer (`rename`,
`check`, `apply` and the migration); strict and by outcome are labels
of one accepted result, counted apart (`verify.md` §7.4). No option
requires either, and the result stores no requirement.

A report that is not of this run is read as none: another plan or
round; states that do not add up to `selected` less `unparsed`; not of
the overlay form, or over an overlay whose `edits` is not this set's id
(an accepted set is verified through its own overlay, §8.1: a tree
report compared nothing the set changed, and another transform's
overlay and report verify nothing of this set); or made over an overlay
other than the run's, or with no overlay given to conclude. It gives
row 3, no verdict, no state counted, every obligation `unseen`
(`spec/landed/verify/WP-070.md` §5).

`--write` and `--patch` act only on `verified`, and on
`verified_with_residue` when every reason for it is permitted:
`--allow-residue` permits residue (other than a token
`not_instantiated` alone, a label: §8.4) and refusals, `--allow-errors` permits
failed runs and `error` reports (`api.md` §2.8 rule 4, §7.4 rule 2).
Neither is implied by the other, and `--allow-residue` only by a
whole run, for text no build compiles (§8.4, WP-947): by default a run
with a failed run or an `error` report writes nothing, however good its
verification. They act on `verified_by_outcome` (WP-284) as on
`verified_with_residue`, with or without a reason. They
never act on a `partial` result unless `--allow-partial` is given, nor
on a result its edit set contradicts: its `edits`, `plan`, `round` and
`transform` must be the set's, with no stale pair or failed spelling,
and its counts the set's
(`slip_verify::conclude::permits`, `spec/landed/verify/WP-070.md` §5).
A `verified` or `verified_with_residue` result's verdict is `verified`
and every observer `verified` or `unchanged`. A `verified_by_outcome`
result's verdict is `not_verified`, its `run_reasons` empty, every
`mismatch` observer by outcome (`mismatch == by_outcome`), every other
observer `verified` or `unchanged`, and some observer `verified`,
`unchanged` or by outcome (C4: a run whose every observer is by outcome
is permitted). The result holds no `ownership`, `kept` or pattern fact
of its own: its `run_reasons`, empty, stand for them, and conclude
writes `verified_by_outcome` only from a run whose §7.4 tier is
`by_outcome`, so none of them is ever read from the verdict alone. Under
`--allow-unparsed` the main file of every unparsed observer is scanned as
a file no observer read.

A state other than `verified` withdraws nothing from the store: the
overlay and the shards stay, for the report and for diagnosis. **Repair**
(changing the edit set in response to findings and verifying again) is
M4; its hook is that a result names everything a second round needs.

### 8.6 The candidate patch

`--candidate-patch <file>` of `rename` and `check` (WP-288) writes the
patch of the result's overlay whatever its state, for the build and the
tests to judge: one export for every consumer. It is not `--patch`: it
asks no permission of §8.5, acts on a result that is not accepted, and
changes nothing else. The result, its state, the transform run record,
the other lines and the exit status (§10.5) are those of the same run
without it. The file is §7.2's patch with one line before it:

```
# slip candidate patch of result <id>: accepted (state <state>)
# slip candidate patch of result <id>: NOT accepted (state <state>); the build and the tests judge it
```

the first when the state is `verified`, `verified_with_residue` or
`verified_by_outcome` (`verify.md` §7.4: accepted), the second for every
other state. A candidate of a result that is not accepted is never an
accepted patch: what it is, the header says, and the command prints the
same words on its line `candidate patch <file>: <words>`. `patch`
skips the line as text before the first file. A refused result has no
overlay: no file is written, and the command says so on standard error
(`slip: --candidate-patch <file>: the result is refused: it has no
overlay; not written`); a file `--patch` would refuse (§7.2: not owned,
not spelled as on disk, stale, outside `--relative-to`) is refused the
same way, with its reason. `--relative-to` of `check` is taken with
`--candidate-patch` only; `rename` takes `--patch` and
`--candidate-patch` together when they name different files.

A consumer that builds and tests a candidate records the build and the
tests each as `passed`, `failed` or `not_run` (never left out) and
counts each run: accepted, and the build or the tests fail (`wrong`);
not accepted, and the tests ran and pass (a false refusal, counted only
there); a candidate that builds and ran no test, counted apart
(`accepted builds untested`, `refused builds untested`), neither right
nor a false refusal; and the two right ones (`cargo xtask corpus script
--build`, `corpus rename --build`, `harness.md` §6.5). A build alone
judges only a failure. The count judges acceptance; it never changes
it.

### 8.7 Multi-pass composition (M4)

In this section a named oracle covers every assertion in its paragraph,
list or table unless a more specific test is named. N and R1–R6 are the
checks in `m4_wide_i4_with_insertions` and `m4_wide_i4_without_insertions`.
R5 also runs the record generator in `m4_r5_generated_set_records`.

A multi-pass run (WP-464) produces a sequence of images `T(0), T(1), …, T(k)`
where `T(0)` is the working tree on disk and each `T(i)` (`i >= 1`) is
represented against `T(0)` by one **flat edit set** `F(i)` and one **overlay**
`OVLY(i)`. Overlays never chain: every pass `i` is built directly over `T(0)`,
and every downstream consumer (`apply`, `patch`, `Declared`, `verify` / G-str)
reads `F(i)` and `OVLY(i)` unchanged. An empty image has the bytes of
`T(0)` and needs no overlay (§8.7.2). See I4,
`m4_map_job_on_base_image_sees_pass1_bytes_without_chaining` and
`m4_cancelled_insertion_keeps_both_passes_and_rungs`.

#### 8.7.1 Flat edit sets and provenance (`EDTS` section 5)

An accepted `EditSet` is a **flat edit set** iff it carries critical section 5
(`flat`, `FlatSet`), omitted when absent so one-pass non-flat `EDTS` files keep
byte-identical encodings (`m4_cond1_non_flat_rejects_zero_width_and_omits_section_5`,
`m4_cond1_one_pass_edts_ovly_patch_byte_identical`,
`m4_cond1_one_pass_run_omits_m4_sections_and_matches_flat_build`).

In a flat edit set, `state` MUST be `Accepted`, `insertions.edits` and
`insertions.groups` MUST be empty, and `flat.provenance` MUST be parallel to
`edits` (`provenance.len() == edits.len()`). A zero-width `Edit` (`lo == hi`,
non-empty `pieces`) is allowed ONLY in a flat edit set; a non-flat edit set
holding `lo == hi` is rejected on validation and on read, and `slip_reduce`
never emits a flat edit set or a zero-width `Edit`
(`m4_flat_drops_raw_groups_and_disallows_unsettled_and_refused_sets`,
`m4_cond1_non_flat_rejects_zero_width_and_omits_section_5`,
`m4_reduce_accepts_homogeneous_base_image_and_emits_non_flat`). Empty files
(`size == 0`) are edited by a zero-width flat `Edit` at `0..0`
(`m4_flat_geometry_and_provenance_invariants_enforced`,
`m4_cond6_empty_file_and_delete_then_repopulate`).

Each `EditProvenance` entry records the R1 fields checked by
`m4_live_and_cancelled_rows_enforce_each_provenance_field`,
`m4_edts_flat_section_5_round_trip_and_uncapped_provenance` and
`m4_cond4_provenance_unions_origins_insertions_macros_and_uncapped_notes`:
- `origins`: non-empty, strictly ascending `ProvenanceSite { pass (>= 1), file,
  lo, hi, rung, insertion: Option<InsertionOrigin> }`, where `InsertionOrigin {
  at, side, rank, token, inline }` preserves the settled insertion's original
  site metadata and whether `compose::settle` wrote it inline;
- `subjects`: sorted unique union of all contributing edits' subjects;
- `tiers`: bitwise OR of all contributing edits' tiers (non-zero);
- `macro_sites`: sorted unique union of all contributing edits' `macro_site`s;
- `notes`: sorted unique union of all contributing edits' `notes`, uncapped
  (while `Edit.notes` remains bounded by `FIRST_MAX`).

Merging edits unions every provenance field without loss or duplication
(`m4_edts_flat_section_5_round_trip_and_uncapped_provenance`,
`m4_cond4_provenance_unions_origins_insertions_macros_and_uncapped_notes`).
Every reader that inspects `insertions.edits` on a one-pass set reads the same
facts from a flat set's provenance (guard G1, wrap-directive accounting, and
edit-count reporting). For insertion
counts the identity is the pass, file, rung, offset, side, rank and bound
token. Count that identity once across live destinations, even when the
same insertion is written at its original position and in multiple copies.
Inline placement is local to the destination
(`m4_insertion_count_carried_insertion`,
`m4_cond4_flat_insertions_readers_guard_and_counts`).

#### 8.7.2 Settling, zero-width ordering, and `flatten(F, ES)`

Settling of `InsertEdit`s runs **exactly once**, through `slip_apply::compose`'s
existing settling pipeline, when an `InsertEdit` enters a flat set
(`settle_to_flat` / `flatten`). No second settler exists and `flatten` never
interprets program text or decides spacing, `#line` directives, or token gaps
(`m4_cond2_single_settling_no_re_settling`). An `InsertEdit` of `ES` bound to a
token written by `F` is validated against `T(k - 1)`'s bytes (from Kiln's parse
of the base image), never by inventing a `T(0)` token
(`m4_cond5_insert_bound_to_token_written_by_base`).

**One carry rule.** In either representation, a copy `[lo, hi)` in
the insertion's file carries that insertion exactly when it carries the
bound token, `lo <= token.lo && token.hi <= hi`, subject to §7.1's nesting
rule. An inner copy that already emits the insertion handles it once.
At the low end an insertion before a contained token travels with the
token. An insertion after the preceding token stays outside. At the
high end an insertion after a contained token travels with it. An
insertion before the following token stays outside. A partial token
never qualifies. The insertion offset alone cannot distinguish these
cases (`m4_settle_after_insertion_at_copy_lo`,
`m4_insertion_count_carried_insertion`, `m4_copy_hi_uses_the_bound_token`).

**One entry (R2a, R5).** For a raw accepted pass `ES`,
`settle_to_flat(ES, pass)` means `flatten(F(0), ES, pass)` with the empty
flat set of that plan, transform and scheme. A raw base is first lifted by
the same operation (`settling_a_carried_edit_matches_empty_base_composition`).
An already-flat next argument is an internal consistency
error (`Invalid`), since the history cannot serve as a new pass
(`m4_flat_cannot_be_a_next_pass`). R6 alone also admits a mathematical
empty step, an accepted argument with no files, edits or other rows.
This gives composition a unit without admitting an empty one-pass EDTS
(`m4_an_empty_step_does_not_legalize_a_malformed_pass`).

**One representation decision per destination (R2b, R3).** Settle each
destination with its token bindings. Write out a root from settled bytes
only if that root's settled span holds an insertion mark. Other roots
retain their pieces through slicing, including intact spelling, identifier
and dependent tags. An unrelated insertion cannot change those landings.
A materialized destination can lose a prior tag when the settler has only
the resulting bytes. This can remove a permission, never grant one (L3,
`m4_materialized_destination_loses_only_permission`).

After settling, a later pass copies the selected bytes of its
input image, which may include any part of an earlier insertion. Expand
the carried edits of each pass in layout dependency order. Preserve raw
`T(0)` slices as copies only where applying the resulting flat set cannot
carry another edit into them. Materialize any overlapping source from
the original bytes, including a slice starting at a flat insertion.
Thus a slice that starts after an insertion cannot pick it up again
(`m4_es_copy_starting_at_pass1_insertion`).

Ordering at one byte offset is deterministic:
- Several zero-width edits at the same offset `p` merge into one flat edit at
  `(p, p)` whose pieces are in the order the later pass observed the bytes
  (`m4_cond3_mixed_same_offset_insertions_deterministic_order`).
- A zero-width edit at `p` meeting a replace edit `[a, p)` or `[p, b)` merges
  into one flat edit over the union `[a, p)` or `[p, b)`, and a flat edit set
  containing an unmerged zero-width edit meeting a replace endpoint is rejected
  (`m4_cond3_zero_width_meeting_replace_merges_over_union`,
  `m4_flat_geometry_and_provenance_invariants_enforced`,
  `m4_insertion_before_replace_keeps_both_origins`).
- A zero-width edit whose pieces become empty (e.g. a later pass deletes a
  pass-1 insertion) is pruned (`m4_cond7_three_pass_bridge_prelude_dependent_rename_respell_delete_prelude`).

**Cancellation (R1, R4).** Consider each absorbed base row independently.
A row that only inserted (empty pre range) and whose entire post interval
the pass replaces contributes a cancelled row. Fold that row with the pass
nodes that replaced its bytes. Remove that member from the live fold even
if the same cluster consumes neighbouring original bytes
(`erasing_insertion_with_neighbour_cancels_only_the_insertion`,
`m4_cancellation_takes_only_the_replacing_nodes`). An overwritten
nonempty pre range, including a pure deletion, remains live. A cancelled
row has no footprint, landing or live insertion count, joins no cluster and
travels unchanged through later passes except for file numbering. An
insertion whose carried replacements empty its expansion, leaving no
output span, is also cancelled. A same-pass cancellation must name
the insertion and one or more distinct nonempty replacement origins.
The validator requires each such replacement to be accounted for by
another live or cancelled row or to lie properly inside a recorded
replacement of the same file and pass that hides it
(`wp464_forged_same_pass_cancellations_are_rejected`, R5).
Only the raw pass
layout still has the copied ranges. R1 checks the exact contributors
against those ranges (`empty_copy_uses_exactly_the_replacements_that_removed_its_bytes`,
`m4_empty_copy_whose_source_is_also_cancelled`,
`cancelled_insert_is_the_only_destination_of_nested_deletions`,
`m4_copy_equal_to_an_edit_is_not_emptied_by_it`,
`empty_insert_expansion_does_not_lose_an_origin`). These
rules are also checked by `m4_overwriting_a_move_keeps_nested_and_root_provenance`
and `m4_cancelled_insertion_keeps_both_passes_and_rungs`.

The binary section starts with the live provenance list in edit order.
Append the cancellation list in composition order, with new records in
file and range order (`wp464_new_cancelled_rows_in_range_order`, R5).
The JSON member is `cancelled`. Omit the second
list and the member when empty. Files named only by these origins
remain in the file table. `F(0)` and a fully cancelled flat set may have
no edits. Applying either to `T(0)` yields `T(0)`. With no edits and no
residue, publish no overlay. The overlay builder rejects an attempt to
construct one.
The one-pass reduce rule in §6.1 remains in force for non-flat sets
(`m4_cancelled_insertion_keeps_both_passes_and_rungs`).

**Admitted residue (R5).** Preserve each pass's admitted sites and supporting
range or insertion refusals, even when a later edit rewrites the site.
Unadmitted refusals remain in the pass
(`m4_unadmitted_refusal_is_only_in_the_pass`).
An accepted flat set containing only residue builds the same identity
overlay as the one-pass set. The corpus I4 check compares it as usual
(`m4_residue_only_set_through_corpus_i4_path`, `m4_residue_kept_beside_edits`,
`m4_later_write_keeps_earlier_residue`).

R5 projects each site and both ranges of its supporting refusal to
`T(0)` in the corresponding file. Original gaps map exactly
(`m4_residue_remaps_files_and_orders_distinct_sites_across_passes`,
`m4_contested_refusal_other_range_maps_to_t0`,
`m4_contested_insert_refusal_other_range_maps_to_t0`).
A range includes the pre-image of every replacement whose output it
intersects (`m4_residue_range_ending_in_new_text_takes_the_whole_pre_image`,
`m4_residue_uses_the_last_intersection_in_its_own_file`).
A point in new text anchors to the start of that replacement
(`m4_insertion_residue_inside_new_text_anchors_at_original_start`).
At an earlier deletion, a range starting there begins after the deletion
and a range ending there stops before it
(`m4_residue_excludes_adjacent_deletions`). For repeated sites union the
expected entities, reasons and observers, keeping one supporting refusal
per §6 key (`m4_project_repeated_residue_across_a_length_change`,
`m4_repeated_residue_unions_expected_entities`,
`m4_one_residue_site_keeps_distinct_refusal_keys`).

Given a base flat edit set `F` (in `T(0)` coordinates) and an accepted pass
edit set `ES` (in `T(k - 1) = apply(F, T(0))` coordinates), `flatten(F, ES)`
produces `F(k)` in `T(0)` coordinates covering all four cases of piece-level
composition:
1. `ES` range inside original untouched bytes of `F`: mapped to exact `T(0)`
   range (`m4_case1_edit_in_original_gap`).
2. `ES` range inside written text or a settled insertion of `F`: replaces the
   exact slice of `F`'s pieces without re-settling
   (`m4_case2_edit_inside_written_text_and_settled_insertion`).
3. `ES` range inside a `Piece::Copy` of `F`: splits ONLY that destination's
   copy piece; any second destination copying the same source range stays
   untouched (`m4_case3_edit_inside_copy_used_in_two_destinations`). Changes
   to the source of a surviving copy cannot leak into it, including
   through a nested carried edit
   (`m4_pass2_source_edit_does_not_leak_into_nested_pass1_copy`,
   `m4_copy_does_not_carry_zero_width_edit_at_hi_endpoint`).
4. `ES` range straddling written text and original bytes (or multiple edits of
   `F`): forms one flat edit over the connected component's `T(0)` union,
   preserving exact pieces and unioning provenance of every absorbed edit
   (`m4_case4_edit_straddling_written_and_original_bytes`).

**Invariant I4.** For every file named by `F`, `ES`, or `F(k) = flatten(F, ES)`,
`apply(flatten(F, ES), T(0)) == apply(ES, apply(F, T(0)))` byte for byte
(`m4_property_invariant_i4_deterministic_with_shrinker`,
`m4_wide_i4_with_insertions`, `m4_wide_i4_without_insertions`,
`m4_cond7_three_pass_bridge_prelude_dependent_rename_respell_delete_prelude`).
**Normal form (N).** Each live flat edit corresponds to exactly one
root span of its overlay, by file and equal pre range. All edits are
roots and all copies read raw `T(0)` bytes without carrying an edit or
insertion. Merge touching edits that both write nothing, as well as the
zero-width adjacencies above. The flat validator rejects each of those violations
(`m4_flat_rejects_nested_edits`, `m4_flat_rejects_carrying_copies`,
`m4_flat_rejects_touching_deletions`). The N oracle compares the root spans built
by apply with the live edit ranges and checks the flat layout.

**Footprints and segments (R1).** For a row `R` of `F`, its pre range
belongs to `T(0)` and its post interval to `T(k-1)`. The segments of a
pass copy are its source range minus the replace ranges it carries.
A segment `[lo, hi)` takes exactly the rows satisfying
`R.post_hi > lo && R.post_lo < hi`. Taking even one byte takes the whole
row (L1). A deletion strictly inside a segment is therefore an origin,
allowing final-gate repair to step back that deletion. A deletion at
either edge of the copy or a carried replacement is excluded (L2).
An overwritten source contributes via the carried node's own copies.
The R1 oracle labels bytes and deletion seams independently of the piece
representation (`m4_copy_of_pass1_text_keeps_writer_provenance`,
`m4_carried_overwrite_does_not_name_the_replaced_writer`,
`m4_insert_copy_keeps_only_the_writers_of_surviving_runs`,
`deleted_writer_attribution_is_path_independent`).

**Contributors (R1).** A cluster records the base rows and pass root
nodes it absorbed. Visit live member rows in original order, then pass
nodes in ascending origin order. Each visited node contributes its own
site, rung and records, followed by the rows taken by its copy segments
and recursively by every carried edit and insertion. A copied insertion's
`inline` comes from settling at that destination. The R1 oracle checks
this fold for every output row, including the cancelled folds above.
Direct controls include `copied_writer_contributes_counts_and_first_observers`
and `carried_insertion_inherits_the_writers_of_its_own_copy`.

| Per-edit record (R1) | Fold |
|---|---|
| Origins and subjects | Sorted unions, with the same subjects on the edit |
| Tiers | Bitwise union |
| Macro sites and notes | Sorted unions with no cap on provenance. The edit takes the first macro site and the first `FIRST_MAX` notes |
| Observers and votes | Independent maxima with votes at least observers |
| First | First-seen order up to `min(FIRST_MAX, observers)` |

**Set records (R5).** The following table is exhaustive. Project only
the incoming pass's places through the range and point rule above
(`to_t0`), including refusal references `other`. An `other_insert` requires
`with_group`, which cannot be admitted. A place inside wholly inserted
text can collapse to its original anchor (L4). Only flat sets allow a
point `changed` claim. It preserves the record with `in_force = false`
and grants no permission to the judge or Declared
(`m4_changed_point_inside_a_live_edit_has_no_force`,
`m4_claim_wholly_inside_inserted_text`). Existing records stay in original
coordinates. Copies do not duplicate placed records at destinations.
The R5 oracle maps the pass positions independently by applying the base,
compares each kind below and validates the complete result. Surviving
file references follow the file path even if earlier files disappear
(`wp464_records_follow_their_file_after_a_hole`).

| Class (R5) | Fields and rule |
|---|---|
| Tables | Require equal `plan`, `transform`, `scheme`. Union `subjects` by id with equal entries on overlap. Take the nonempty `rules` table or the common table. A conflict is `Invalid` (`m4_reject_disagreement_in_identity_tables`, `wp464_conflicting_subject_is_invalid`) |
| Changes | Union `changed` by key, projected place and reason. Recompute `in_force` on the surviving flat edits (`wp464_in_force_is_an_open_overlap`, `wp464_point_claim_inside_a_wider_edit_is_not_in_force`, `wp464_equal_claims_union_once`) |
| Reports and instances | Union projected `reports` by report. Keep projected `instances` within a flat edit or at a retained refusal site (`wp464_equal_claims_union_once`, `wp464_instance_follows_its_refusal`, `m4_instance_survives_a_wider_live_edit`) |
| Admitted records | Add all `residue`, `refusals`, `insertions.refusals` and `pins` of a pass with residue, and none from a pass without it. Union by each kind's key. Combine the evidence for equal residue sites and keep the earlier refusal on equal keys. The correspondence between residue and refusal sites remains exact (`m4_generator_makes_both_admission_classes_without_filtering_a_trial`, `m4_one_residue_site_keeps_distinct_refusal_keys`) |
| Last pass | Take its `basis`, `unparsed` and `counters`, and the maximum `round` (`wp464_round_is_the_maximum`, `m4_later_pass_image_claims_and_last_pass_counters`) |
| Per-pass outcomes | Omit `kept`, `unresolved`, `unresolved_reasons`, `insertions.kept`, `insertions.unresolved` and `failures`. The pass's edit set retains these outcomes and any unadmitted refusals or pins (`m4_only_the_pass_keeps_its_outcomes`, `m4_unadmitted_refusal_is_only_in_the_pass`) |
| Emptied | `groups`, `insertions.edits` and `insertions.groups` are empty (`m4_flat_drops_raw_groups_and_disallows_unsettled_and_refused_sets`) |

**Wide oracles beside I4.** Both `m4_wide_i4_with_insertions` and
`m4_wide_i4_without_insertions` use seed `0x5eed`, three files and three
passes, with `SLIP_I4_TRIALS` controlling the trial count. Discard invalid
input layouts before composition. A composition error is a failure. Shrink
and print a failing pass on its original input. Besides sequential bytes
(I4), check N, R1 and R5 above and the following laws on every valid case.

| Oracle | Observable equality |
|---|---|
| R2a | Compare every field after settling pass 1 and after composing it with the empty flat set |
| R2b | Force writing out every destination and compare ranges, bytes, spelled and dependent landings, live and cancelled records, edit fields and set records. Only the literal or copy representation can differ |
| R3 | Add an unrelated insertion in a fresh file and a valid extra edit or insertion in an existing file. Match rows by path and compare footprints as below. Exclude only records of the addition itself |
| R4 | Find every previous live or cancelled origin and every new edit or insertion in the resulting live or cancelled rows |
| R6 | Composing an empty pass preserves the whole base except for the last-pass fields |

**Irrelevance (R3).** Compare `A` without site `x` and `B` with it.
In `B`, mark every row naming `x`, at home or in a destination
carrying it. In the two images together, repeatedly mark any row
whose footprint touches or overlaps that of a marked row in the
same file, until no row can be added. Use the least such closure.
The R3 oracle derives these sets from footprints alone and reports
the untouched rows compared and the marked counts on each side.

Every untouched row must appear unchanged in the other image, in
every field. The union of the marked footprints in `A` together with
`x`'s own footprints must equal the union of marked footprints in
`B`, with no byte gained or lost. N fixes the resulting spans and R1
fixes their contents. This permits two former deletions that shared
a span to split when one starts writing bytes. R4 also applies across
the comparison. Every former origin must appear on a live or cancelled
row of `B`. Set records remain equal except for the added site's own
records (`extra_insertion_splits_the_edd_deletion_without_losing_a_member`,
`affected_component_follows_consecutive_sites_and_stops_at_a_gap`).

`cargo xtask corpus target run <target> --assert-flatten-i4` forwards
the flag through corpus migration to `slip migrate run`. The first
pass composes `flatten(F(0), ES)`. Compare the result against sequential
apply and against the published overlay blobs, byte for byte. A
difference fails the run and names the file and first differing byte
(`wp464_target_run_forwards_the_flatten_assertion`,
`wp464_migrate_run_checks_flatten_i4`,
`wp464_corpus_assertion_detects_a_different_overlay`).

Downstream `patch`,
`Declared.tokens`, and `verify` G-str stringized-argument acceptance operate on
`F(k)` and its overlay unchanged
(`m4_downstream_final_patch_two_pass_flat_set`,
`m4_downstream_declared_tokens_two_pass_flat_set`,
`m4_downstream_stringized_argument_acceptance_on_two_pass_flat_set`).

#### 8.7.3 Image store object (`IMAG`), map on base image, and mixed-image basis

An **image object** (kind `IMAG`, version 1, section 1 `image`, stored under
`images/<id>.imag`) records one pass's image:
`plan`, `pass (>= 1)`, `flat` (`EDTS` id), `overlay` (`OVLY` id), `base`
(`opt<IMAG id>`, `None` iff `pass == 1`, history only), `declared` (`DECL` id),
and canonical sorted `residue` (`m4_imag_round_trip_binary_json_and_content_id`,
`m4_imag_validation_rejects_bad_pass_base_and_residue`,
`m4_map_job_on_base_image_sees_pass1_bytes_without_chaining`).

A map job on a base image carries `base_image: opt<digest>` in worker Protocol 6
(`exec.md` §5.2; refused on `Phase::Verify`:
`s5_2_job_extra_reaches_the_worker`,
`s5_2_run_with_refuses_what_the_task_refuses`). The map worker reads `IMAG`,
loads ONLY `IMAG.overlay` over `T(0)` (never reading or chaining `IMAG.base`),
parses through that single overlay so emitted claims carry the overlay's post
blob ids, and records `base_image` in `SHRD` critical section 51 (`base_image`,
Map-only, omitted when `None`:
`m4_shrd_section_51_base_image_round_trip_and_map_only`,
`m4_map_job_on_base_image_sees_pass1_bytes_without_chaining`).
A map job fails if an image has a different content id than requested
or a named overlay file was read from disk on the final parse
(`m4_map_refuses_image_stored_under_wrong_id`,
`m4_map_job_rejects_disk_header_on_final_parse`).

Every shard given to a single `slip_reduce` invocation MUST share the same
`base_image` (`None`, or the same `Some(id)`), including `Diagnosed` shards.
Mixing shards from different base images is an **internal consistency error**
(`ReduceError::Input`), never a site outcome or plan-time refusal
(`m4_reduce_refuses_mixed_image_basis_none_and_some`,
`m4_reduce_refuses_mixed_image_basis_two_distinct_images`,
`m4_mixed_image_basis_across_runs_is_refused`,
`m4_reduce_refuses_mixed_image_basis_even_when_one_shard_diagnosed`,
`m4_reduce_accepts_homogeneous_base_image_and_emits_non_flat`).

## 9. Native rename

`slip::refactor::rename` at Level A
([01](../docs/design/01-transform-api.md) §6): implemented in Rust in
`slip_refactor`, configured by `Rename` (§3), run in the map phase after
the digest walk. It renames **functions, variables, classes** (a class,
struct or union that is no template, WP-944), **enumerations** (WP-1065) **and
named namespaces** that are not at the global scope (WP-998). Its request is
`indivisible`: the rename is applied everywhere or nowhere.

### 9.1 The target

`target` is a qualified name from the global namespace: `a::b::f` is
`[a, b, f]`. An entity **matches** if its key (`digest.md` §3; read
with `Keys::key`, §9.7) has the name `identifier(f)`, its parent chain
to `root` is, innermost first, entities named `b` then `a` of kind
`namespace`, `class` or `class_template`, and its kind is allowed:

| `TargetKind` | Key kinds |
|---|---|
| `function` | `function`, `function_template` |
| `variable` | `variable`, `variable_template` |
| `any` | all four |
| `class` | `class` |
| `any_with_class` | all five |
| `namespace` | `namespace`, and no other value takes one in (WP-998) |
| `enumeration` | `enumeration`, and no other value takes one in (WP-1065); the command line's word is `enum` |

The command line asks for `any_with_class` when `--kind` is not given
(before WP-944 for `any`): a class of the target's name, until then a refusal,
is renamed, and with it the functions of that name in its scope. A target
without a class ends as before; its request has another id.

Every match is a **seed**: all overloads of the name in that scope are
renamed together. Members of unnamed namespaces and of inline namespaces
match only when the request names the namespace, which for an unnamed one
it cannot ("Open questions").

An entity that has the target's name and scope and another key kind (a
kind `--kind` excludes, or a class template, an enumeration, a field, an enumerator, an alias, a
namespace, a concept) is a seed with the flag `unsupported`. So is an
entity with C language linkage
that is declared with the target's name in the target's scope: its key
has the parent `c_linkage` whatever namespace declares it (`digest.md`
§3), so it never matches, and it is recognised by the scopes that
enclose its declaration.

A using-declaration with the target's name in the target's scope is no
seed of either kind: it is the §9.2 follower of what it names
(`docs/wp/WP-120.md` item 3).

### 9.2 Subjects

- **Seeds**: §9.1.
- **Candidates**: every virtual member function whose name is the old
  identifier, in every observer, whatever class it is in. With each, a
  **link** to every function it overrides. Overriding ties functions
  across classes that no single observer need see together; reduce closes
  the seeds under the links (§5.2), so a rename of one virtual function
  renames its whole family and no other.
  What a function overrides is read from the front end's record of the
  functions each one overrides directly, never from names and
  signatures; the functions looked at are every declaration named like
  the old identifier and every function of that record so named (a
  member of an instantiated class included), each taken to its origin
  (`api.md` §5.5) as a reference to it is. A function of a family that
  has no key cannot be a subject, so its link cannot be recorded: the
  function at the other end is `unsupported`, and the family is refused
  rather than split. A destructor, an operator or a conversion function
  never arises (overriding keeps the name; a destructor is not named by
  an identifier); were one reached, the function reaching it would be
  `unsupported`. A covariant return or `final` changes nothing.
- **Followers**, each with `of` the entities it follows:
  - a using-declaration that names subjects, and each using-shadow it
    introduces whose target is a subject (`of`: the entities named). The
    using-declaration's `of` is **every** entity it names, subject or
    not, so that an overload set partly selected is `mixed_follower`
    (§5.2); its name is claimed with it as the subject. **Hidden
    shadows** (`docs/wp/WP-120.md` item 3 and its fix round): a
    declaration that a member of the using-declaration's class hides or
    overrides is not introduced ([namespace.udecl]/14), and the front
    end records the shadow it still makes for it as hidden by that
    member (`hidden_shadow`, which names the **hider**). The
    using-declaration's `of` leaves out the targets of hidden shadows,
    unless every shadow it makes is hidden (then it is every target). A
    hidden shadow is a follower whether or not its target is a subject,
    with `of` its target and its hider (a party with no key makes it
    `unsupported`). A using-declaration is looked at when it names a
    subject or when a subject hides what it names. The digest writes no
    unit for a hidden shadow (`docs/wp/WP-119.md` item 6), so what the
    using-declaration does is no party: the rename is accepted only when
    the target and the hider are renamed together or neither is; the mix
    is `mixed_follower` (§5.2): hider renamed, target not, or the reverse
    (`struct D : B { using B::f; void f(); }`, with `D::f()` or with
    `B::f` renamed, neither virtual), where the hidden declaration
    becomes visible in `D`, a change of the program. Target and hider
    renamed, using-declaration kept (`struct D : B { using B::f; void f()
    override; }`, `B::f()` and `D::f()` renamed, `B::f(int)` not) is
    right in C++ and verifies; so is the using-declaration renamed, target
    and hider not (`struct B : A { void f() override; void f(int); };
    struct D : B { using B::f; void f(int); }`, `A::f` renamed: `using
    B::g;`, and `B::f(int)` stays hidden by `D::f(int)`). A shadow hidden
    by an implicit member (an assignment operator or a constructor,
    declared on use) stays a unit of the digest; it and its hider are
    names no rename reaches (§9.1), so it is never a follower.

    The rule is decided per class from what each observer records: a
    shadow hidden in `D` says nothing of a class `E : B` with `using
    B::f;` and no `f()`, whose shadow of `B::f()` is not hidden and
    puts `B::f()` in `E`'s using-declaration's `of` (`mixed_follower`
    there: the using-declaration would have to name both names). A seed
    at `D::f` reaches the same subjects through the link and is decided
    the same way.

    **What a using-declaration names** (`docs/wp/WP-127.md` item 1) is
    read from its declarator, not from its shadows alone: until Kiln
    WP-3145 (`690711450`, in Slip's pin since WP-163), when a member of
    the class declared **before** the using-declaration hid or overrode
    a declaration the declarator names, the front end made no shadow for
    it at all (one marked hidden when the member came after), so the
    shadows depended on the order of the members; Kiln now makes the
    hidden shadow in either order, and the rule stands. The named set is
    the members of the nominated class named like the declarator (the
    class's own lookup table: what it declares, a using-shadow of it
    taken to its target, one it hides left out), or, when it declares
    none, the one set its bases give; bases that give different sets,
    or a shadow whose target is not in the set, make it unknown, and a
    using-declaration whose set is unknown is a follower `unsupported`
    when it names a subject, a subject hides what it names, or a member
    of its class named like it is a subject; its `of` is then its
    shadows' targets **and every member of its class named like it**, so
    that the follower is selected (and refused) when the rename renames
    all of them and is `mixed_follower` when it renames part (a hider
    that is a subject otherwise left it unselected, its flag inert, and
    the rename accepted without verifying). Lookup through bases that
    give different sets by dominance ([class.member.lookup]/6) is not
    built: such a set is unknown, a limit (it refuses). A named
    declaration without
    a shadow is hidden: by the member that overrides it (Kiln's record of
    overriding), which is of its family and renamed with it; or, when
    none does, by a member that corresponds to it ([namespace.udecl]/14:
    the same parameter-type-list, cv-qualification and ref-qualifier),
    which Kiln does not name. Correspondence is told exactly only
    between non-static member functions that are no templates and whose
    function types are not dependent (the canonical parameter types,
    variadic-ness and qualifiers compared); any other member named like
    it counts as one that may hide it. Then it and those members
    are in the using-declaration's `of`, so that renaming the hider and
    not the hidden declaration, or the reverse, is `mixed_follower` (the
    using-declaration with the shadow's role; a declaration without a
    shadow that no member could hide is introduced). So `struct A { void
    f(int); }; struct B : A { virtual void f(); }; struct D : B { void
    f() override; using B::f; };`, `n::B::f` or `n::D::f` to `g`, is
    rewritten to `using B::g;` and verifies in both orders (it was
    WP-119's known mismatch F2), and `struct B { void f(); void f(int);
    }; struct D : B { void f(); using B::f; };` refuses with `D::f` or
    `B::f` the seed, in both orders; `struct A { virtual void f(int); };
    struct B { void f(); }; struct D : A, B { void f(int) override; void
    f(); using B::f; };` from `n::A::f` is accepted and verifies in both
    orders (`D::f(int)` does not correspond to `B::f()`). An inheriting
    constructor's shadows (`using B::B;`) are another name and never
    followers. A using-declaration that names a class and functions of
    one name has both in its `of`; the class is a seed of another kind
    when it is in the target's scope (§9.1).

    A
    using-declaration that has no key (one at block scope is no unit)
    is no follower: its name is claimed for the subjects it names, or
    `refuse(mixed_set)` when it also names an entity that is not one. A
    using-declaration that introduces no shadow of its own (it repeats
    one of its scope) is taken through the declaration it redeclares,
    and claimed `unresolved` where the front end links none. A dependent
    using-declaration (`using Base<T>::f;`) names nothing in its pattern
    and its name is claimed `unresolved`; the using-declaration of an
    instantiated class made from it, when it names a subject, is a
    follower of what it introduces **and** of the pattern's
    using-declaration, which this rename does not edit: with a subject
    selected it is `mixed_follower` (`template <class U> struct Base : X
    { void f(); }; template <class T> struct F : Base<T> { using
    Base<T>::f; };` with `F<int>` used and `Base::f` renamed: the kept
    name would name `X::f(int)`, which `Base<U>::f` hid). A reference
    found through a shadow denotes its referent (§9.3);
  - a member of a class template specialisation instantiated from a
    subject, when its key has the old name (`of`: the member of the
    template). "Instantiated from" is the link the front end records
    (`instantiated_from`), asked of every declaration of the member and
    followed through the whole chain of patterns, as the digest follows
    it (`digest.md` §3.4); `of` is the subject the member was
    instantiated from directly. A member of an implicit or explicit
    instantiation of the class, an explicit specialisation of a member
    (`template <> void S<int>::f() {}`) included, is one; a member of an
    explicit or partial specialisation of the class is not: it is
    declared there and linked to nothing, another entity, and its names
    are `keep`s. Such a follower's key follows the pattern member's; its
    rule gives the key following gives, which the digest accepts
    (`digest.md` §3.4), so it is not flagged for that (§9.5). A name of an explicit specialisation of a member, and a
    reference to it, are claimed for the seed (the member of the
    template), for a static data member as for a member function: a
    redeclaration the front end does not link is taken through its
    entity, which it does link (`api.md` §5.5). A seed in a pattern is
    unflagged only when every place the unit shows naming it is claimed,
    or flags it: a friend of a member of a dependent specialisation,
    which the front end records with no declaration, makes it
    `unreachable`, and a member of an instantiated specialisation that
    the front end links to no pattern makes it `unsupported` (§9.5);
  - an unnamed class or enumeration that the subject names (`digest.md`
    §3.3, `unnamed_by`): the class or enumeration a declaration of the
    subject declares an object of (through pointers, references and
    arrays), whose key is named `unnamed_by` the old identifier and has
    the subject's parent. One whose key `Keys::key` refuses makes the
    subject `unsupported`: whether the subject names it cannot be told.

  **Templates' patterns** (`docs/wp/WP-120.md` items 1 and 2). A
  candidate, a seed or a using-declaration declared in the pattern of a
  class template or of a partial specialisation (as a member of it or of
  a class nested in it: `families::in_class_pattern`) is a subject like
  any other, not flagged; its followers are the members of the
  specialisations instantiated from it, above. A family is
  linked through the pattern: every function a link reaches is taken to
  its origin, so an overrider of a member of an instantiated
  specialisation (`struct D : B<int> { void f() override; }`) is linked
  to the member of the template, and an overrider in a pattern whose
  base is not dependent is linked by the record of the pattern's member
  (the front end records it whether or not the template is
  instantiated). A pattern whose base is dependent (`template <class T>
  struct G : T { void f() override; }`) has no record until it is
  instantiated: instantiated in the observer, the instantiation's link
  counts for the pattern member (its origin); instantiated in no
  observer, its member is no subject and its name is a `keep` (what the
  rename does not see, §9.5). The using-declaration of an instantiated
  class follows the pattern's; its shadows, which the front end does not
  link to the pattern's, follow their targets with rules of their own.

  A local class is in no class pattern for this purpose, whatever
  encloses its function (a function template, a generic lambda, a
  variable template's initialiser, a member function of a class
  template; item 4): the front end links each instantiated local class's
  member to the pattern's, its key holds the instantiated function's or
  variable's key, which maps with the subject (below), and no
  declaration outside the pattern can name it (an explicit instantiation
  or specialisation names no local class). So its members need no
  record, and the rename is right for every instantiation
  (`wp120_local_classes_of_templates_end_to_end`: a variable template
  and a function template, each instantiated twice, verify; the local
  class's member left behind is a difference).

  Entities whose keys hold a subject's key as parent or in a
  discriminator (a function template's specialisations, local types,
  default arguments) need no record: they map with the subject
  (`digest.md` §3.4).

The `rule` of a subject of any role is the rule under which the entity,
declared with the new identifier in the same scope, has the key it has
now: `Keys::rename_rule(entity, new_name)`. For the one follower whose
key does not hold the identifier as its name (an unnamed class's name is
`unnamed_by` the variable's), the rule is made from the entity's `Key`
(`Keys::key`, §9.7) with the inner name replaced: found as the key with
`unnamed_by(new_name)`, with the parent, kind and discriminator the key
has, to be called by the name it has now. A follower for which
`Keys::key` refuses has no key and cannot be listed: the subject it
would follow has the flag `unsupported` instead (§9.5).

### 9.3 Written references

For each subject of the observer, rename claims `replace` at every token
that is the subject's name. Where the name is found, and which piece the
replacement is:

| Reference | Found from | Piece |
|---|---|---|
| Every declaration and the definition of the entity: its declarator-id's last name. Redeclarations in other files, friend declarations, block-scope `extern` declarations, out-of-line definitions (`void N::f() {}`: `f` only), a template's declarations, explicit specialisations and instantiations, partial specialisations of a variable template (`v<T*>`, whose key's parent is the template's, `digest.md` §3.4) | Kiln's declaration extents (`kiln/spec/ast.md` §19) | literal |
| An id-expression: a call, `&f`, `&C::f`, a use of a variable; in evaluated and unevaluated operands, default arguments, default member initialisers, template arguments. The function overload resolution selected is the subject; a name that selects a non-subject overload of another scope is a `keep` | the written-reference table, role `expr` | spelled |
| A class member access `a.f`, `p->f`, `a.C::f` (member function or static data member) | role `member` | spelled |
| A qualified name: only the last component is the name. Qualifiers are not edited: a rename moves nothing | the same entries | spelled |
| A template name with arguments: `f<int>(x)`, `a.template f<int>()`, `v<int>` | role `template` (for `a.template f<int>()`) or `expr` | spelled |
| A using-declaration's name (`using B::f;`, `using n::v;`). The using-declaration is a follower (§9.2); Kiln also records `using-decl` with the first declaration introduced, which is delegated to the follower row (never silently skipped: a `using-decl` with no `UsingDeclaration` row refuses `unsupported_role`) | declaration extents + role `using-decl` | literal |
| A friend function declaration redeclaring an earlier function (`friend void f(int);`), a qualified friend (`friend void N::f();`, `friend void B::f();`), a non-dependent friend function template specialisation (`friend void f<>(int);`), and a friend of a member of every specialisation of a class template (`template <class T> friend void n::S<T>::f();`, Kiln WP-3008). **Verifies only outside a class template** (inside a class template the edit is produced, while `slip_digest` marks the friend and class template indeterminate `spelling/friend-name`; `spec/landed/edits/WP-149.md`) | role `elaborated` (and declaration extents where present) | spelled (joins to literal when also in declaration extents) |
| An explicit specialisation, partial specialisation, or explicit instantiation (definition or declaration) of a function template, variable template, or member of a class template specialisation (`template <> void f<int>(int)`, `template void n::f<int>(int);`, `template long n::v<long>;`, `template void S<long>::f();`, `extern template void S<char>::f();`, `template void S<int>::f();` after explicit specialisation) | role `spec-target` (and declaration extents where present) | spelled (joins to literal when also in declaration extents) |
| An out-of-line qualified redeclaration or definition (`void N::f() {}`, `void S::f() {}`, `int S::v = 0;`) | role `redecl` (and declaration extents) | spelled (joins to literal when also in declaration extents) |
| An overriding function. It is a subject by a link (§9.2) | as the first row | literal |
| A non-dependent name in a template pattern, resolved at the definition | the table | spelled |
| A class, wherever it is named as a type: a type specifier (`T x;`, `new T`, `sizeof(T)`, `V<T>`, `operator T()`, `catch (T&)`), a qualifier (`T::m`), a base specifier, a member initializer that names the base or the class itself, an elaborated type (`struct T`), a friend class, the injected class name (WP-944) | roles `type`, `nns`, `base`, `mem-init`, `elaborated`, `redecl`, `spec-target`, `expr` | spelled |
| The name of a constructor or a destructor of a class that is a subject: in the class, out of line, of a constructor template | declaration extents | literal, with the class as its subject |
| The same name in a reference: `p->~T()`, `using T::T;` (no follower: it names a class and no overload set) | roles `member`, `using-decl` | literal, with the class as its subject (of a destructor call the entry of role `type` at the same token names the class) |
| The same name in a friend declaration, `friend T::T();`, `friend T::~T();`, which declares nothing and whose entry has no referent | Kiln's written form of the friend (`kiln/spec/ast.md` §23) | literal, with the class as its subject |
| A constructor or a destructor named by a typedef or an alias of the class: `using Alias::Alias;`, `p->~Alias()` | the using-declaration's qualifier; the entry of role `type` at the token | none: the alias keeps its name (`keep` when it is spelled like the old one) |
| A dependent name in a template pattern | §9.4 | literal |
| A name in a macro argument (tier 1). Each substitution votes; when a copy is also pasted, `note` reports (§2.2) | as its row | as its row |
| A reference in a macro's body (tier 2, WP-1103), when every copy of the token that the parser received in this observer is a reference to a subject, and none was pasted, invoked, read by a directive or only stringized. Each `#define` is one site. A name there that denotes no subject is a `keep` | `slip_kiln::sites::body_token`, the front end's preprocessing record | as its row; unproved: none, `refuse` (`macro_body`, or `pasted`) with a note `cause <name>` for each cause |
| A declaration's own name in a macro's body (an explicit specialisation or instantiation, an out-of-line redeclaration and a befriended function included); a name pasted, or crossing (tiers 3, X) | `slip_kiln::sites` | none: `refuse`; of a pasted one `note` reports (§2.2) |
| A name of a subject in a role not served for its target kind (below) | the written-reference table, every remaining role | none: `refuse(unsupported_role)` + `note` report naming the role |

| An enumeration (WP-1065), wherever it is named: a type specifier, a cast, a template argument, `sizeof`, a qualifier (`E::A`), an elaborated type (`enum E x;`), `using enum E;`; its declarations, opaque ones too, are literal as in the first row | roles `type`, `nns`, `elaborated`, `redecl`, `using-decl` | spelled |
| A namespace (WP-998), in every opening of it: `namespace N {`, each part of `namespace a::N::b {`, `inline namespace N {` | declaration extents | literal, with the namespace as its subject |
| A namespace (WP-998), wherever it is named: a qualifier at any depth, the namespace of a using-directive, the target of an alias | roles `nns`, `using-directive`, `ns-alias` | spelled |

**Role × target kind table (WP-149).** Rename reads every written-reference
role Kiln records (`slip_kiln::written::written_refs`, with `operator` and
`ud-suffix` left out at `slip_kiln::written::left_out`, WP-163); there is
no role filter. A reference whose referent's origin is **not** a subject
is claimed `keep` in every role (except `using-decl` already claimed by
its `UsingDeclaration` row). When its origin **is** a subject, the table
decides the action by `(role, key kind)` with no wildcard and no silent
skip (`spec/landed/edits/WP-149.md` gives source examples and "For Kiln"
notes for widening):

A **class** that the request's kind allows (WP-944; under an older kind every
role refuses, as in the last column) is served in `type`, `nns`, `base`,
`mem-init`, `elaborated`, `redecl`, `spec-target`, `expr` and `member`: edit
(`spelled`, joined to `literal` with a declaration's own name). `using-decl`
is edited when it names the class (`using T::T;`) or served by the
follower's row of §9.2 (`using n::T;`). It is refused (`unsupported_role`) in
`template`, which Kiln never records for a class that is no template, and in
`using-directive`, `ns-alias`, `concept`, `designator`, `operator`,
`ud-suffix` and `label`, none of which names a class
(`refs.rs::wp944_role_table_of_a_class`).

A **namespace** (WP-998), under the kind `namespace` alone, is served in `nns`,
`using-directive` and `ns-alias`: edit (`spelled`). Every other role refuses
(`unsupported_role`); none of them names a namespace. A reference to an alias of
the namespace denotes the alias, and stays
(`refs.rs::wp998_role_table_of_a_namespace`).

An **enumeration** (WP-1065), under the kind `enumeration` alone, is served in
`type`, `nns`, `elaborated`, `redecl` and `using-decl` (which is also the role of
`using enum E;`): edit (`spelled`, joined to `literal` with a declaration's own
name). Every other role refuses (`unsupported_role`)
(`refs.rs::wp1065_role_table_of_an_enumeration`). The other kinds:

| `RefRole` | `Function` / `FunctionTemplate` | `Variable` / `VariableTemplate` | Kinds §9.1 does not allow yet (`unsupported` seed) |
|---|---|---|---|
| `expr` | edit (`spelled`) | edit (`spelled`) | refuse (`unsupported_role`); future: edit for `Field` (in member body), `Enumerator` |
| `member` | edit (`spelled`) | edit (`spelled`, static data member) | refuse (`unsupported_role`); future: edit for `Field` |
| `template` | edit (`spelled`, `FunctionTemplate` only; non-template `Function`: refuse `unsupported_role` — unreachable: Kiln never records `template` for a non-template) | edit (`spelled`, `VariableTemplate` only; non-template `Variable`: refuse `unsupported_role` — unreachable: Kiln never records `template` for a non-template) | refuse (`unsupported_role`); future: edit for `ClassTemplate`, `AliasTemplate` |
| `using-decl` | served by §9.2 `UsingDeclaration` follower row (refuse `unsupported_role` if no row) | served by §9.2 `UsingDeclaration` follower row | served by §9.2 `UsingDeclaration` row (target seed is `unsupported`) |
| `elaborated` | edit (`spelled`, joins to `literal` with `decl_names`; **verifies only outside a class template**) | refuse (`unsupported_role` — unreachable: Kiln never records `elaborated` for a variable) | refuse (`unsupported_role`); `Enumeration`: edit (WP-1065) |
| `spec-target` | edit (`spelled`, joins to `literal` with `decl_names`) | edit (`spelled`, joins to `literal` with `decl_names`) | refuse (`unsupported_role`); future: edit for `ClassTemplate` |
| `redecl` | edit (`spelled`, joins to `literal` with `decl_names`) | edit (`spelled`, joins to `literal` with `decl_names`) | refuse (`unsupported_role`); `Enumeration`: edit (WP-1065) |
| `type` | refuse (`unsupported_role`) | refuse (`unsupported_role`) | refuse (`unsupported_role`); `Enumeration`: edit (WP-1065); future: edit for `Alias` |
| `nns` | refuse (`unsupported_role`) | refuse (`unsupported_role`) | refuse (`unsupported_role`); `Namespace`: edit (WP-998); `Enumeration`: edit (WP-1065); future: edit for `NamespaceAlias`, `ClassTemplate`, `Alias` |
| `base` | refuse (`unsupported_role`) | refuse (`unsupported_role`) | refuse (`unsupported_role`); future: edit for `ClassTemplate`, `Alias` |
| `mem-init` | refuse (`unsupported_role`) | refuse (`unsupported_role`) | refuse (`unsupported_role`); future: edit for `Field` |
| `using-directive` | refuse (`unsupported_role`) | refuse (`unsupported_role`) | refuse (`unsupported_role`); `Namespace`: edit (WP-998); future: edit for `NamespaceAlias` |
| `ns-alias` | refuse (`unsupported_role`) | refuse (`unsupported_role`) | refuse (`unsupported_role`); `Namespace`: edit (WP-998); future: edit for `NamespaceAlias` |
| `concept` | refuse (`unsupported_role`) | refuse (`unsupported_role`) | refuse (`unsupported_role`); future: edit for `Concept` |
| `designator` | refuse (`unsupported_role`) | refuse (`unsupported_role`; fields are `KeyKind::Field`, not allowed by §9.1 yet) | refuse (`unsupported_role`); future: edit for `Field` (`{.f = 1}`, `offsetof(S, f)`) |
| `operator`, `ud-suffix` | left out at `written::left_out` (WP-163); refuse (`unsupported_role`) if delivered | left out at `written::left_out` | left out at `written::left_out` (future: operator / literal-operator rename) |

**The pieces.** A *literal* replacement is `literal(new_name)`. A
*spelled* one is `spelled(K, new_name)`, with `K` the key id, with no
rules, of the origin of the entry's referent (`api.md` §5.5: for a
specialisation or a member of an instantiated class, the template or the
member of the template), when every derivation of the token in this
observer has that one origin; a token whose derivations have different
origins, all subjects, is written as a literal. `K` is then a subject of
the shard.

Why two kinds. A spelled piece is checked directly by the trusted base:
where it lands, the post-image must resolve the name to `K`
(`verify.md` §10). That check does not depend on the unit that holds the
name being compared, so it also covers a reference inside an exempt
unit. A declaration's own name is not a reference the front end
records, so an obligation there could never be seen; what checks it is
the entity's rule: a declaration left under the old name, or given
another, is an entity whose key does not line up (`removed` and `added`,
or `stale`, `verify.md` §9). The same holds for a using-declaration's
name: although Kiln records `using-decl` with the first declaration
introduced, a using-declarator names an overload set (and may have hidden
shadows), so the rename claims it through its `UsingDeclaration` follower
row (§9.2) with a literal piece checked by the follower's rule.

The name of a constructor or a destructor is a literal for the same reason:
the front end's entity there is the member, whose key is not the class's, and
the member's key, whose parent is the class, is what checks it (WP-944).

A name token spelled like the old name that denotes an entity that is not
a subject of the observer is claimed `keep` (§4.2).

Not references, never claimed: comments; string and character literals;
identifiers in preprocessor directives; text in a conditional group the
observer skips; a macro argument that is never substituted.
Verification does not cover them (`verify.md` §8, "Text"); §8.4 lists
them. The operand of `#` is no reference either, but when it is an
argument the parser also sees by substitution, it is edited with that
argument (§2.2, "An argument also stringised or pasted"): after the edit
the old name is gone from the file, so §8.4 does not list it, and
verification reports the unit that holds the string as changed. An operand
of `##` that is such an argument is edited in the same way, and a note says
what becomes of the made token.

A reference the language makes without a token (the `begin` of a
range-based `for`, a coroutine's `await_ready`, `get` for a structured
binding) cannot be edited. Rename claims nothing for it; the post-image
then fails to parse or resolves differently, and the run is not verified.

### 9.4 Dependent names

A dependent name in a pattern has no entity until instantiation, and its
identifier is part of the pattern's digest (`digest.md` §8).

| The name is | The front end gives | Claim |
|---|---|---|
| the unqualified callee of a dependent call (when no instantiation is evidence) | the declarations `S` found at the definition (`WrittenRefs::found_at_definition`) | under `dependent: offer` (the default): `S` not empty and all subjects, and no enclosing scope captures `new_name`: `replace` (if an enclosing scope captures `new_name`: `refuse(captured_at_instance)`). `S` not empty and none a subject: `keep`. Mixed: `refuse(mixed_set)`. `S` empty (or definition lookup not closed by dependent base / unresolved using): `unresolved`. Under `dependent: refuse`: all-subject `S` is `unresolved`, none-a-subject is `keep`, mixed is `refuse(mixed_set)`. Under `dependent: leave`: `unresolved` |
| any other dependent name (`T::f`, `x.f`, `x->f`, a call found only by argument-dependent lookup, `this->f` with a dependent base, or an unqualified call with instantiation rows) | per instantiated specialisation, the entity the name resolved to | under `dependent: offer` (the default, §3): every one a subject, and no instance captures `new_name`: `replace` (some instance captures `new_name`: `refuse(captured_at_instance)`, with a `note` report naming the specialisation and the declaration found; `refuse(instantiated)` under `dependent: refuse`). None a subject, and one a declaration named like the old name: `keep`. Mixed: `refuse(mixed_instances)`. No instantiation is evidence: `unresolved` (or row 1 above for an unqualified dependent call). Under `dependent: leave`: `unresolved`, neither row read |

A `replace` here has a `dependent(new, old)` piece and **no `changed`
entry**: no unit is withdrawn from the comparison for a token. Reduce
declares each landing of the piece as a token (`Declared.tokens`, §6.2),
and the walk of the post-image writes the name at a declared token with
its old spelling where Kiln's per-specialisation rows say that every use
an observer instantiated denotes a subject a declared rule renames
(`spec/digest.md` §8.2, WP-294). Everything else in the unit that holds
the name (its holder: the front end's innermost declaration whose extent
holds it, `Keys::unit_of`) is compared as before, so the holder is equal
only when the edited token is its one difference. `offer` is the default so a rename proposes dependent
sites instead of silently breaking callers whose instantiations fail to parse
on the post-image; `leave` stays available for runs that want dependent names
left as residue. WP-139 first
put the holder's key in `Declared.changed`; its second review showed
that this withdrew every other name of the holder from the comparison,
so that a non-dependent name beside the edited one could rebind to the
renamed entity and the run be `verified` (a generic lambda in an
ordinary function, an `if constexpr` branch no instantiation keeps, an
unused default argument, another observer's preprocessing of the
holder; `spec/landed/edits/WP-139.md`, "Second review").

**Why row 2 edits on the instantiations the run saw** (the offering
form, `docs/wp/WP-139.md`; the supervisor's ruling of 2026-11-23 on
`spec/landed/edits/WP-127.md`, "The offering form"):

- The guarantee of a run is over its observers, for every reference: a
  translation unit outside the run that calls `S::f` directly breaks as
  one that instantiates `call` with another class does. A dependent
  name is not a different promise; it is a place where that limit
  shows.
- Verification proves it for what the run saw: every specialisation an
  observer made before is made again and binds the renamed entity, or
  the run is not verified (`derived_changed`, a unit added or removed,
  an instantiation that no longer parses). For the pattern itself it
  holds because its unit is compared with the edited tokens mapped
  (`spec/digest.md` §8.2, WP-294); `leave` keeps dependent names
  untouched when desired.
- Refusing instead makes the rename of any member that a template calls
  through its parameter impossible, where the evidence to do it
  correctly is in hand.

`dependent: refuse` (§3, `--dependent=refuse`, §10.1) keeps the
refusing form of `docs/wp/WP-127.md` for a run whose observers are known
not to be the program (a library's own tests): a name every
instantiation binds to a subject is `refuse(instantiated)`; the other
outcomes are as under `offer`. `dependent: leave` reads no row: every
name of row 2 is `unresolved` and records no instance.

Read precisely (`docs/wp/WP-073.md`, `docs/wp/WP-139.md`):

- **Row 2 is the front end's table.** Kiln's per-specialisation entries
  (`kiln/spec/ast.md` §18.9, `WrittenRefs::specs()`; one row per pattern
  entry and specialisation the observer made, with the `entity` the name
  denotes there), read through `slip_kiln::written::instances`. Nothing
  else: the join of WP-127 (an instantiation's expression at the name
  token) is gone and is not a second source. A shape for which the table
  has no row is `unresolved` (the next bullets; the shapes found are in
  `spec/landed/edits/WP-139.md`, "For Kiln").
- **What "binds" is.** A row with an `entity` binds the name to it. A
  row without one (the name stayed dependent in a partially substituted
  pattern, a member of an unknown specialisation) is not evidence, nor
  is the absence of a row (not instantiated in this observer, or a shape
  the table does not record); the name is `unresolved` unless another
  row decides it.
- **Which entity a declaration or a resolution is** is decided as for a
  written reference (§9.3): through its using-shadow, taken to its
  origin (`api.md` §5.5) and to the digest's entity, then looked up among
  the observer's subjects. A member of an instantiated class resolved to
  in row 2 is therefore the member of the template, and a claim names
  that subject. An entity not named like the old name is no subject and
  counts among those that do not bind one, but alone it makes no `keep`:
  it is the table's row for something this rename does not read (a type
  a nested-name-specifier names), not evidence that the name means
  something else.
- **"Every one", "none" and "mixed"** are over what this observer gives:
  the set `S` in row 1, and in row 2 every row of the pattern's entry,
  one per specialisation the observer made. Two observers that
  instantiate differently make different claims at one site (`replace`
  and `keep`, in either order), and reduce sees the disagreement:
  `contested` (§5.4). An observer that does not instantiate claims
  `unresolved`, which joins with the other's `replace` (§5.4): the edit
  is made and checked in the observer that instantiates.
- **`subjects` of the claim**: for a `replace` or a `refuse`, the
  subjects among the entities of `S` (row 1) or among those resolved to
  (row 2); none for a `keep` or an `unresolved`.
- **Instances.** Each row that is evidence at a row-2 claim that is not
  `unresolved` is an instance of the shard (§4.5): the claim's place,
  the specialisation's key and display, the subjects it binds the name
  to. Reduce joins them over observers, with the number of observers
  that made each specialisation, and keeps those at an accepted edit or
  at a refusal of a site (§6): the report's section of names edited on
  instances (§10.5), and the specialisations a refusal was made on.
- **No holder is exempt.** A row-2 `replace` adds nothing to `changed`
  (above), wherever its name lies: in a function, a class, an alias
  template's pattern or a requires-clause the front end encloses by the
  translation unit, or in a macro body (where the `replace` needs the
  proof of §9.3, and is a `refuse` without it).
- **A dependent using-declarator** (`using T::f;`) is not claimed by
  row 2: what it names is §9.2's (the mixed follower of its
  instantiations), and its name stays `unresolved`.
- **Row 1** reads `WrittenRefs::found_at_definition` on unqualified
  dependent call entries (`REF_DEPENDENT_CALL`, `QualLink::None`) when no
  instantiation row is evidence and neither `FOUND_DEPENDENT_BASE` nor
  `FOUND_UNRESOLVED_USING` is set. When instantiations are present, row 2
  decides using the per-specialisation table and runs per-instance capture
  checks.

This is where rename guesses, and where it leans on verification most:

- A `replace` from the first row can be wrong for one instantiation: the
  call there may have selected, by argument-dependent lookup, a function
  that is not a subject. The post-image then selects something else in
  that specialisation. Its derived unit differs (`derived_changed`), and
  the run is not verified.
- A row-2 `replace` is proved for the specialisations the observers
  made, and for no other: one made only by a translation unit outside
  the run (a dependent project, a header-only user) is not checked. The
  report lists each name edited this way with the specialisations seen
  (§10.5).
- An `unresolved` name that should have changed leaves an instantiation
  that does not parse, or one that resolves differently, in every
  observer that instantiates it. If no observer instantiates it, nothing
  detects it; it is residue (`dependent`).
- A row-2 `replace` declares its token; the holder is compared with the
  name mapped (`spec/digest.md` §8.2). Every unit is compared, the holder
  included, so a name beside the edited one that rebinds is a difference
  still (`changed`), as is the edited name where a row of this parse binds
  something no rule renames from the old name to the new one. The tests
  are named in `spec/landed/edits/WP-139.md`, "Second review", and in
  WP-294.
- **Per-instance capture checks** (`docs/wp/WP-152.md`). One list of
  what guards a dependent name edited on instances against capture by a
  non-subject declaration named `new_name` — what it **inherits** from
  §9 and what WP-152 **adds**:
  1. *Inherited — `name_taken` (§9.5)*: a scope a subject's name enters
     (transparent scopes, bases of the subject's class at any depth, and
     non-template derived classes visible in the observer) already
     declares `new_name`, or a macro named `new_name` is defined in the
     unit.
  2. *Inherited — derived-unit verification (`verify.md` §1, §4)*: every
     specialisation an observer made before is made again and compared
     in the post-image, so any rebinding in an instantiation differs
     (`derived_changed` or a compile error). A row-2 `replace` carries a
     literal piece rather than a spelled piece (`verify.md` §10),
     because one pattern token can resolve to different specialisations
     per instance; it therefore does not carry a `spelled(K, new)`
     obligation and relies on the derived units' digests.
  3. *Added (WP-152) — class member access (`t.f`, `p->f`, `this->f`,
     `t.B::f`; `RefLookup::Member`)*: in every instance where the
     specialisation's AST keeps the rebuilt `MemberExpr`, post-image
     `[class.member.lookup]` for `new_name` runs in the qualifier class
     (when qualified) or the object class (with implicit derived-to-base
     and qualification adjustments peeled; never explicit casts). A class
     on the lookup path whose own name is `new_name` (injected-class-name,
     `[class.pre]/2`), or any non-subject `new_name` in the starting
     class, a derived class above the subject's class, the subject's own
     class, or any other base (virtual or non-virtual — no virtual-base
     dominance rule is applied), is a capture:
     `refuse(captured_at_instance)` with a `note` report naming the
     specialisation and the declaration or class found. A non-subject
     `new_name` declared only in a proper base directly hidden by a
     subject's class is hidden by the renamed entity in the post-image
     and is **not** a capture. Whenever no lookup class can be recovered
     from `spec`'s AST (default arguments, `decltype` in a local type
     alias, alias templates, requires-clauses, substituted signatures, …)
     or a walk/depth limit (`WALK_LIMIT`, `BASE_DEPTH_LIMIT`) is hit, the
     check **fails closed** (`refuse(captured_at_instance)` with a `note`
     report saying the context was not recovered or the limit was hit),
     with the one exception that if no class in the translation unit
     declares a member named `new_name` and no class is itself named
     `new_name`, no member or qualified class lookup can capture it and
     the check accepts.
  4. *Added (WP-152) — qualified name (`T::f`, `&T::f`, `D::f`;
     `RefLookup::Qualified`)*: the same post-image
     `[class.member.lookup]` in the instance's nominated class, read
     from the rebuilt `DeclRefExpr` (or qualified `MemberExpr`) in the
     specialisation, with the same fail-closed rule when no context is
     recovered or a limit is hit.
  5. *Added (WP-152) — argument-dependent lookup (`f(t)`;
     `RefLookup::Adl`, `RefLookup::Both`)*: `[basic.lookup.argdep]/4`
     lookup for `new_name` in `SpecRef::adl`'s associated namespaces and
     classes (functions and function templates, admitting an `ADL_ONLY`
     hidden friend only when lexically in an associated class; ignoring
     non-functions and friends of non-associated classes). Any
     non-subject found is `refuse(captured_at_instance)` with a `note`
     naming the candidate found — **deliberately including non-viable
     overloads**, because Slip does not perform overload resolution
     (pending Kiln's overload facts). Missing `SpecRef::adl` fails
     closed.
  6. *Added (WP-152, fail-closed) — ordinary unqualified lookup at the
     pattern's definition (`RefLookup::Unqualified`, and the ordinary
     half of `RefLookup::Adl` / `Both`)*: walks enclosing scopes from
     `DependentName::enclosing` outwards (classes via post-image member
     lookup, functions via `lookup_local` and declared locals, parameters
     and template parameters, namespaces and the translation unit via
     `lookup_local` and `using_directives`), stopping at a scope that
     declares a subject named `old_name` and no non-subject `new_name`.
     Any non-subject `new_name` found is `refuse(captured_at_instance)`.
  7. *Waiting on Kiln (now fail-closed, not accepted unchecked)*:
     (a) `Member` and `Qualified` dependent names whose lookup context
     class is not recovered from `spec` (alias templates,
     requires-clauses, substituted signatures, default arguments,
     `decltype` in a local type alias) refuse `captured_at_instance`
     whenever any class in the translation unit declares or is named
     `new_name` (waiting on `SpecRef` to carry the lookup-context class);
     (b) ordinary unqualified lookup at the pattern's definition refuses
     conservatively over enclosing scopes without point-of-declaration or
     nested-block precision (waiting on Kiln's post-parse lexical
     unqualified lookup at a `WrittenRef` entry;
     `spec/landed/edits/WP-152.md`, "For Kiln").
- A dependent name inside its holder's key (a trailing return type, a
  parameter type, a trailing requires-clause; `digest-kinds.md` §3.3,
  §3.4): the edit changes the holder's own key, so the post-image lacks a
  key the pre-image had and has one it did not (`removed`, `added`, not
  `changed`). Accepted and not verified (loud), as every row-2 `replace`
  is now; a comparison that maps tokens inside one unit does not cover
  it, since the unit itself is another (`spec/landed/edits/WP-139.md`,
  "Findings" 4).

**What the digest sees of a substitution.** A substitution whose
expression the front end does not keep (a default template argument, an
alias template's pattern, a constraint's satisfaction, a signature
substituted during deduction) is seen by the digest by its outcome: the
argument's value or type, the alias's type, the candidate chosen; and,
since WP-156 fix round 4, by what its names bound where the front end
records a specialisation's own row for the name (Kiln §18.9; a site-9
entry, `spec/digest.md` §2.4). A dependent name there with no such row
whose binding moves is not seen by verification when the outcome is the
same. For a name the rename leaves `unresolved` (a default template
argument has no row in the rename's table at the pin), the name is
residue `dependent` (§8.4), and the report names the token; where its
specialisation's row moves, the digest's verdict is a difference
(`wp139_no_row_with_a_fallback_is_residue`), and where it has none, it
would be `verified` and the run is `verified_with_residue`. What was
tried is in `spec/landed/edits/WP-139.md` ("Findings", "For Kiln").

### 9.5 Refusals

Rename sets a subject's flags (§4.1), which refuse the run (§5.2):

| Flag | When |
|---|---|
| `read_only` | a declaration of the entity is in a read-only file. A function that overrides one of a library is refused this way, through its link |
| `unsupported` | another kind (§9.1); a constructor, destructor, operator, conversion function, literal operator or deduction guide reached through a link; an entity with C language linkage; `main`; a function of a virtual family linked to one that has no key (§9.2); a subject whose type is an unnamed class whose key cannot be computed (§9.2); a follower whose rule cannot be made (§9.2); a party of a follower that has no key (§9.2). A subject whose key follows a pattern member (a member of an instantiated specialisation of a class template, a follower of §9.2; a function defined as a friend in an instantiated class template; `digest.md` §3.4) keeps its rule (§4.1) and is **not** flagged: the digest accepts a rule on an instantiated member's key that gives exactly the key following gives (`docs/wp/WP-119.md` item 1), which the rename's rule does when the pattern member is renamed with it, and makes any other indeterminate (`key/rule-on-instantiated-member`), which verification reports; every subject in a class pattern (§9.2, `families::in_class_pattern`; a candidate and a using-declaration follower included), when the unit has a member named like the old name in an instantiated specialisation of any class template (not an explicit specialisation of the class) that the front end declares and links to no pattern (a member template explicitly specialised as a template, `template <> template <class U> void S<int>::g() {}`: which member it specialises is not recorded at this pin, so neither is its class). Otherwise a subject in a class pattern, a virtual seed or candidate included (`docs/wp/WP-120.md` item 2), is not flagged: in an observer that does not instantiate the class it has no follower and nothing is refused, provided every place the observer shows naming it is claimed or flags it (§9.2) |
| `name_taken` | a scope the entity's name enters declares an entity named `new_name`, or a macro named `new_name` is defined in the unit (the rename reads the unit's preprocessing record, and `run` refuses a unit parsed without it, §9.7). The scopes a name enters are its semantic scope and, outwards from it, every transparent one: an unscoped enumeration, an anonymous union or struct, a linkage specification, `export`, an inline namespace (in both directions: a name in an inline namespace enters the enclosing one, and an entity declared there is taken for one in the inline namespace). A block-scope `extern` declaration enters its innermost enclosing namespace. For a namespace, every part of it the observer sees; for a class, the class and its bases at any depth, read from each class's definition; and a class derived from the entity's class that declares `new_name` (it hides the renamed member). A template parameter enters no scope: one named `new_name` takes nothing. `name_taken` is what one observer sees; it is set only where the unit sees both. A declaration of `new_name` of the same kind and signature in a unit that does not see the target is caught by verification, not by the rename: the run's rules apply in every observer (`verify.md` §2.1), so there it takes the target's key and the digest shows it removed and added (`crates/slip_digest/tests/rules/verify/name-taken-in-another-unit`). One of another signature, kind or class there is no clash (an overload, or a name no unit sees with the target) and verifies equal (`name-taken-in-another-unit-overload`) |
| `unreachable` | the subject is referenced where the front end records no name token. A class (WP-944): it, or a constructor or a destructor of it, has a written declaration whose name `slip_kiln::written::decl_names` does not give (`compl T();`: the token before the name is not `~`). For attribute arguments at this Kiln pin (`crates/slip_kiln/tests/written.rs` `wp160_attribute_arguments_probe`, `docs/wp/WP-160.md`): expression arguments of known GNU/Clang/standard attributes (`cleanup` / `gnu::cleanup`, `enable_if`, `diagnose_if`, `alignas`, `aligned` / `gnu::aligned`, `annotate`, `assume_aligned`, `[[assume(...)]]`), type arguments of known type-argument attributes (`clang::preferred_name`, `gsl::Owner`, `gsl::Pointer`), GNU-spelled thread-safety capability expressions (`__attribute__((guarded_by(...)))`, `pt_guarded_by`, `requires_capability`, Kiln WP-2170), and the second and later expression arguments of an unknown GNU attribute **are** recorded as written references, edited and verified (`hazard-attribute-argument`); **not** recorded at this pin (so not edited, and not detected as `unreachable` — left to verification or residue if they spell the old name): C++11-spelled thread-safety attributes (`[[clang::guarded_by(...)]]`, skipped unparsed as unknown), unknown C++11 attributes (`[[unknown(...)]]`), a lone identifier as the first argument of an unknown GNU attribute (`__attribute__((unknown(N)))`), identifier-argument attributes (`callback`), and string-literal linker-name attributes (`alias`, `ifunc`, `weakref`: strings, not name tokens). Field designators (`.x`) and `offsetof(S, x)` are recorded as `Role::Designator` in Kiln; rename targets functions and variables only (§9.1 does not allow `Field` yet), so a non-subject designator is `keep` and a designator naming a `Field` subject is refused `unsupported_role` (§9.3). A dependent friend specialisation in a class template (`friend void f<>(T);`), whose entry is `Role::Elaborated` `REF_DEPENDENT` (Kiln WP-3008), stays `unresolved` under `dependent: leave` (row 1 of §9.4 is still pending). Explicit instantiations of function templates, variable templates, and members of class template specialisations (`template void S<long>::f();`, `extern template void S<char>::f();`, and `template void S<int>::f();` after an explicit specialisation, WP-066 F4) are now reached by `Role::SpecTarget` and declaration rows (WP-149): their followers carry no `unreachable` flag and are edited and verified end to end (a hypothetical member explicit instantiation recorded in neither table stays `unreachable`). A friend naming a member of every specialisation of a class template (`template <class T> friend void n::S<T>::f();`) is now resolved by Kiln WP-3008 to a `Role::Elaborated` reference to the pattern member and edited (or refused `macro_body` if macro-spelled; verifies only outside a class template until `slip_digest` reads `ColdDeclData::friend_form`); only one whose qualifier names no single pattern (`template <class T> friend void n::S2<T, int>::f();`) stays `DEPENDENT` with no entity, is claimed `unresolved`, and flags every subject in a class pattern `unreachable` |

**A name free elsewhere** (`free_in`, WP-943). With `--free-in <qualified
namespace>` (§10.1) the new name must be free in that namespace too: a
move that follows the rename would collide there. Every observer, with a
subject or without one, looks at the declarations `name_taken` is decided
from (every row of `written::decl_names` named `new_name`, a
using-declaration included, and each name a `using enum` introduces) and
the scopes each enters, as above; one that enters
the namespace, through any of its openings, in any file, makes the name
taken. So does a macro named `new_name` defined anywhere in the unit. The
name given is matched from the global namespace, an inline namespace on
the way named or left out; an unnamed namespace is not left out, and an
alias or a class is no namespace. The observer writes the section
`free_in` (60, `model.md` §8): the namespaces it declares, and whether the
name is taken; and one `note` report for each namespace, at the first
declaration found, and one for the macro. Reduce refuses every seed
`name_taken` (§5.2) with the observers that found it. A namespace that no
observer declares names nothing: `reduce` and `rename` stop with an input
error (`free-in: no observer declares the namespace …`) and make no edit
set, unless no observer answered (`no_observer`, §5.1). Without the option
nothing here is asked, except for a **namespace** (WP-998): the command line adds
the scope that holds it to `free_in`, because two namespaces of one name in one
scope are one namespace also where no observer sees both.

and claims `refuse` (§4.2) at a reference it found and cannot edit (§2.3),
at a written reference to a subject in a role not served by §9.3's table
(`unsupported_role`, with a `note` report naming the role and place),
and at a name what it names cannot be told or the edit cannot verify:
`mixed_set` (§9.2), `mixed_instances`, `instantiated` and
`captured_at_instance` (§9.4).

**What the rename does not see.** An overrider in a class template
whose base is dependent (`template <class T> struct G : T { void f()
override; }`) that no observer instantiates with a base in the family
is linked to nothing: it is no subject, and its name is claimed `keep`
(§9.2). The rename is then wrong for every later instantiation with
that base, and nothing reports it: a `kept` range is not residue
(§8.4, its row), and no observer makes the instantiation that would
differ. Where one observer instantiates the pattern and another does
not, the first claims `replace` and the second `keep` at the same
name: `contested` (§5.4), a refusal
(`wp120_dependent_base_over_two_observers_is_contested_simulated`).
The same holds of a local class deriving from `T` (§9.2: it is in no
class pattern) in a function template that no observer instantiates
with a base in the family (`template <class T> int t() { struct L : T
{ void f() override {} }; ... }`), and in a member function of a class
template that is instantiated but whose member function is never
called with such a base (`template <class T> struct S { int t() {
struct L : T { ... }; ... } }; S<n::B> s;`: the class is instantiated,
the member's body is not): `L::f` is kept
(`s9_5-not-seen-local-class-dependent-base-in-function-template`,
`-in-member-not-called`), and two observers of which one instantiates
it are `contested`
(`wp120_local_class_dependent_base_over_two_observers_is_contested`).

Not refused, and left to verification: a non-dependent use that would
resolve to another entity once renamed (the new name hides, or is hidden
by, a declaration in another scope, or a local or a template parameter
named `new_name` in a function that uses the subject), which a spelled
piece reports as `denotes_other` (the verifier's spelled-entity check,
`docs/wp/WP-096.md`) and a digest as a difference (for a dependent name
edited on instances, see the unified capture-check list in §9.4); a
reference without a token (§9.3); a string that names the entity for the
linker (`alias`, `ifunc`: "Open questions").

### 9.6 What a rename declares

By §6.2: the rule of every selected subject and follower; `changed` is
empty (no holder of an edited dependent name is exempt, §9.4). `renamed` is
empty (every rule of a rename is a subject's, in force only if the
subject is selected); nothing is `created` or `removed`; there is no
group, and `reports` holds only `note` reports attached to
`captured_at_instance` (§9.4) and `unsupported_role` (§9.3, §9.5)
refusals, and those of `free_in` (§9.5).

The claim verified is that of `verify.md` §1: in every selected observer
the post-image is the same program as the pre-image except that the
entities the rules name have the new name; no observer still has one of those entities under its old name
(`verify.md` §9); and every reference written as a spelled piece denotes
the entity it was written for (`verify.md` §10).

### 9.7 Interface

`slip_refactor` (depends on `slip_model`, `slip_kiln`, `slip_digest`; it
may name `slip_kiln::kiln`, `spec/harness.md` §3):

```rust
pub fn run(transform: &Transform, unit: &slip_kiln::Unit<'_>, keys: &mut slip_digest::query::Keys<'_>,
           files: &dyn Fn(kiln::source::FileId) -> Option<FileRef>) -> Result<Edits, String>;
```

It reads the subject through six things and nothing else of the front
end's tables:

| From | What |
|---|---|
| `slip_digest::query::Keys` (`docs/wp/WP-087.md`) | key ids and keys with no rules, the unit that holds a declaration, `rename_rule` |
| `slip_kiln::written` (`docs/wp/WP-067.md`) | the written references of the unit, deduplicated, with role, name span and referent; the names of declarations from the declaration extents |
| `slip_kiln::ranges` (`docs/wp/WP-084.md`) | the file range of a name's span, or none: Kiln's `editable_file_range` (§2.2), which needs Kiln at or after `913a490bb` |
| `slip_kiln::sites` (`docs/wp/WP-068.md`) | why there is none, and where a person must look (§2.3) |
| `Unit::pp_record` | the macros the unit defines, for `name_taken` (§9.5) |
| `slip_kiln::written::instances` (`docs/wp/WP-139.md`) | Kiln's per-specialisation table (`kiln/spec/ast.md` §18.9): for a dependent entry, each specialisation the observer made and the entity the name denotes there (§9.4) |
| the AST's lookup tables (`docs/wp/WP-127.md`) | the members a class declares under a name (`Ast::lookup_local`) and a using-declaration's qualifier, for what it names (§9.2) |

`run` is a function of the unit: two parses of the same inputs give equal
`Edits`. It returns `Err` for a unit parsed without `ParseOptions::written`
or without `ParseOptions::pp_record`: a guard does not depend on the caller
remembering an option.

## 10. Commands

The usage lines are in `exec.md` §8; this section says what the commands
do. An `<id>` is a prefix of 4 to 64 hexadecimal digits that matches
exactly one file of its kind in the store, as for `--plan` (`exec.md`
§8.2).

### 10.1 `map` and `rename`

`slip map` runs the map phase of a transform:

1. Opens the store exclusively; builds or finds the plan as `parse` does.
2. Builds the transform request (§3) and publishes it.
   - `--from`, `--to`, `--kind`: a rename. `--from` is split at `::` (a
     leading `::` is allowed and ignored). An entity with the target's
     name and scope whose kind `--kind` excludes (for example, a variable
     under `--kind function`) is a seed with `unsupported` (§9.1) and
     refuses the run `subject_unsupported`, rather than `no_subject`.
   - `--transform <file>` with `--transform-arg <option>` repeated: a
     script. The command compiles the transform unit once, stops with the
     error of `api.md` §12 if it does not compile, and puts its
     `TransformId` in the request (`docs/wp/WP-092.md`). `--indivisible`
     sets the request's flag. The budgets are the defaults of `api.md`
     §2.5.
   - `--dependent offer|refuse|leave` (a rename; default `offer`) sets the
     request's `dependent` (§3, §9.4). `map` and `rename` accept it; with
     `--transform` it is a usage error, and `reduce`, `check` and `apply`
     refuse it as an option not theirs.
   - `--free-in <qualified namespace>`, repeatable (a rename): sets the
     request's `free_in` (§3, §9.5), split like `--from`, sorted, one given
     twice kept once. `map` and `rename` accept it; with `--transform`, or
     with a value that is no qualified name, it is a usage error.
   - `--strict-residue` (`rename`; not with `--allow-residue`, a usage
     error): in a whole run too, residue needs `--allow-residue`
     (§8.4, WP-947).
   - `--write-unjudged` (`rename`; not with `--strict-residue`, a usage
     error): in a whole run, a macro argument that every reader dropped
     is edited too, unjudged (§8.4, WP-962). Without it such a place is
     left and listed. Where a compile is left out it changes nothing.
   - `--owned` and `--readonly` are made real paths. A path given in both,
     once resolved, is an `Input` error (`<path>: given as --owned and as
     --readonly`).
3. Takes a new round (§8) and runs the phase of `exec.md` §5 with jobs
   that carry the request's id (`Job.transform`).
4. Publishes the transform run record (§10.6) and prints the first lines
   of §10.5.

`slip rename` is the whole run of a native rename: steps 1 to 3 with a
rename request, then `reduce`, then `check`, then, with `--write` or
`--patch` and a state that permits it (§8.5), what `apply` does, and,
with `--candidate-patch`, writes the candidate (§8.6). It publishes one
transform run record for all of it and prints the report (§10.5).
`rename` without `--write`, `--patch` or `--candidate-patch` changes
nothing outside the store.

`slip rename --renames <file>` does several renames as one: one map
phase, one image, one verify phase, and all or nothing is written
(`spec/landed/edits/WP-1005.md`). A file with one `rename` line is the
run of `--from`, `--to` and `--kind`.

The whole run of a script as one command is M3's
(`docs/demos/demo-3.md`); until it exists a script is run as `map`,
`reduce`, `check`, `apply`.

### 10.2 `reduce`, `check`, `apply`

- `reduce` runs §5 over the map shards of a round, with the request the
  shards name, and publishes the edit set and the declared changes. It
  prints `edits <id>`, `state <state>`, and `declared <id>` if there is
  one. An edit set is always of a finished map phase, and this is
  `reduce`'s promise: before it reads anything else, every observer the
  round's map phase selected has a map shard of the round, `ok` or not
  (§8.2). One with none, or with bytes that are not its shard (an
  interrupted `map`: its job cancelled or never started), is an input
  error naming its main file, the same as `check`'s, whatever
  `--allow-unparsed` says; no edit set is written. `apply` cannot know
  the round and does not check it again.
- `check` takes an edit set, which need not be the one reduce made, builds
  the overlay, runs the verify phase (§8.2, §8.3), scans and concludes.
  `--declared` defaults to the declared changes of the edit set (§6.2),
  derived again. It is `rename` from the apply step on, and it is how a
  test gives the trusted base an edit set that is wrong on purpose
  (`harness.md` §6.4). The edit set's `plan`, `round` and `transform` must
  be those of the round's map shards. An accepted set with an `insert`
  edit, of a plan with an observer guard G1 names (§4.2), is an input
  error before apply builds anything, naming the first
  such observer, its main file and the argument or file G1 matched
  (WP-174 I0; `reduce` refuses such a set itself). `--report <file>` writes the verify
  phase's report (`verify.md` §7.1, §9.4, §10.5); `--findings` and
  `--locate` are `verify`'s (`exec.md` §8.7). `--candidate-patch <file>`
  (with `--relative-to <dir>`) writes the candidate (§8.6).
- `apply --result` performs §7.2 or §7.3 for a published result.
- `apply --recover` is §7.3's recovery. It is the only command that runs
  on a store with a journal.

`slip parse` and `slip verify` are not part of a transform's run: a map
shard made by `parse` has no `edits` section, and `verify` (`verify.md`
§5.1, the tree form) checks a post-image that someone else made.

### 10.3 Protocol

The messages are `exec.md` §5.2, protocol 2: a map job of a transform
carries `transform`, the request id; a verify job carries `post` (§8.3).
A worker reads the request, the overlay, its blobs and the declared
changes from the store, which it opens shared. How a verify job loads an
overlay's blobs is `verify.md` §5.1, "Loading".

### 10.4 The store

Added to `exec.md` §2 (`declared/` is there since M1):

```
<store>/
  transforms/<request id>.trfm
  edits/<edit set id>.edts
  overlays/<overlay id>.ovly
  results/<result id>.rslt
  blobs/<content digest>             file contents: the bytes, no container
  runs/<plan id>/transform.<round>.<started_unix_ns>.run       RUNT (§10.6)
  write.journal                      §7.3; present only during a write
```

A blob is published like every file (`exec.md` §2). A reader checks a
blob's digest when it reads it; a blob that does not hash to its name is
an `Input` error.

`write.journal` is created exclusively under its own name, written and
synced there (`exec.md` §2.1 "The journal"): no temporary, no link
(`harness.md` §11). A crash before it is synced leaves an interrupted
journal (§7.3 step 2): a prefix of its head, or shorter than the total
its head declares; `apply --recover` removes it.

A journal at its declared length (or longer) that does not read whole is
damaged after its publish: a flipped bit, a bad read, or a power loss
that left the file at its full length with its tail zeroed (a file
system may extend a file before its data reaches the disk). It is
malformed and kept: `--recover` refuses it (`Input`, naming the file)
and says nothing about what was touched, because the write may have
renamed any number of its files. What the user does then: look at the
files of the write (`git status` or the like on the tree) and at the
staged files (`.<name>.slip-<16 hex digits>`, beside each file) the
write left; restore each file the write touched, from version control
or from its pre-image blob in `<store>/blobs/` (named by the content
digest the overlay's `pre` gives, `slip apply`'s overlay); remove the
staged files; then remove `write.journal` by hand. Slip does not do
this itself: with the journal unreadable it cannot know which files
the write had renamed.

**What a write promises about names** (`harness.md` §11). `--write`
(§7.3), `--patch <file>` (§7.2) and `--report <file>` (§10.2) each
replace **the file at the path given** by renaming a new file over it;
that is all Slip promises. `--write` refuses a file with a second hard
link (`hard_linked`, §7.3 step 1), so it never renames over a name
whose file has another; a link made after the check is outside the
promise. A `--patch` or `--report` path that is one name of a file with
others is replaced at that path only: by the standard the other names
keep the old file, and on a file system that fails `cargo xtask fscheck`'s
`link-rename-over` row they read as the new one. That is the file
system's, and Slip does not work around it. `slip_apply`'s tests with a
hard-linked target (`crates/slip_apply/tests/write.rs`,
`s7_3_disk_refusals`) remove the second name before any write and read
no other name after one.

### 10.5 Output and exit status

On standard output, after the plan lines of `parse` (`exec.md` §8.2) when
the plan was built:

```
transform <request id>
round <n>
map: selected <n>, ok <n>, not ok <n>, failed runs <n>
edits <id>
state <accepted|refused>
edit <n> in <n> file(s); shared <n>; most observers <n>; nested <n>
groups <n>, rejected <n>                  omitted for an indivisible request
kept <n>; unresolved <n>
reports: note <n>, review <n>, error <n>  omitted when all are 0
refused <cause> <n>                       one line per Cause with a non-zero count, in its order
declared <id>: rules <n>, exempt <n>
overlay <id>: files <n>, spellings <n>
verify: verified <n>, unchanged <n>, mismatch <n>, not_parsed <n>, unverifiable <n>, never_parsed <n>, failed <n>
tier <strict|by_outcome|not_accepted>: strict <n>, by_outcome <n>, not_accepted <n>[; run reasons <reason> …][; limits open_configuration <n>]   verify.md §7.4 (WP-284; limits WP-290)
agreement: stale <n>, unused rules <n>
identical: unchanged <n>, rule matched <n>, walks differ <n>       Rule U (verify.md §5.5); omitted when the first two are 0
walks differ <main file>                  one per observer of the third count, in plan order
ownership: conflicts <n>, unkeyable <n> (folded <n> observer(s))   omitted when both are 0 (WP-150)
ownership pending: <n> observer(s)        omitted when 0 (WP-180 re-check e, N-E2); only under a namespace rule (verify.md §9.3, WP-290)
spellings: passed <n>, failed <n>
residue: dependent <n>[ (not_instantiated <k>)], not_compiled <n>, not_planned <n>; mentions <n>
result <id>
state <State>
limit open_configuration at <path>:<line>:<column> in <main file>: <causes> (…)   `apply` only (WP-290): one per limit of the stored result (§8.5), in its order, the text of verify.md §9.4; the main file from the result's plan, the observer id when the store has no plan
written <n> file(s)                       or: patch <path>
```

`map` prints the first three lines. Lines for steps that did not run are
omitted. Then the details, each list in the order of its record, paths
relative to `--relative-to` when given:

```
renamed <n> places; <m> written unjudged; <k> left    these two only for a `rename` in a whole run without `--strict-residue` whose tree was scanned (§8.4, WP-947)
place <path>:<line>:<column>: <class>, <not judged, compiled in no build | left>
refusal <cause>[ <reason>][ (the front end records no declaration holding the name)]: <path>:<line>:<column>: <display of the subject>[ in macro <name>] (<n> observer(s), first <main file>)
refusal <cause>: <display of the subject> (<n> observer(s), first <main file>)
report <severity>: [<path>:<line>:<column>: ]<message> (<n> observer(s), first <main file>)
failed run <kind>: <message> (<n> observer(s), first <main file>)
pasted arguments: <n> edited argument(s) are also pasted by a macro; the `report note` at each names the macro and the made token    when n > 0 and the state is `not_verified` or `incomplete` (§2.2, WP-1102)
finding <kind> <name>: <n> observer(s), first <main file>[: <path>:<line>:<column>]
ownership pending <causes> at <path>:<line>:<column> (no rule matched a key of <main file>; a dependency's own build may enter the group)    the lines of verify.md §9.4 (section 44, WP-180 fix round 4), after the ownership lines of verify.md §9.6; under a namespace rule only, and each makes the result not verified
limit open_configuration at <path>:<line>:<column> in <main file>: <causes> (a group this build skips holds an inclusion; a configuration no compile command enters may read the changed entities, and this run does not check it)    verify.md §9.3, §9.4 (WP-290): section 44 without a namespace rule; changes no state, and is stored in the result (§8.5)
skipped <include | embed> <operand> at <path>:<line>:<column> ...    the lines and counts of `spec/landed/verify/WP-242.md` §3
note: verify.ownership.cmdline_once_guard_skips <skips> (guard or once skip of a read-only file decided by a command-line macro or forced include; another build's flags may enter the file; not refused, limit (iii))    verify.md §9.4, WP-247 fix round 1; omitted when 0
note: verify.ownership.cmdline_skipped_groups <groups> across <sites> site(s) (command-line macro skipped read-only conditional group; not refused, limit (iii))    section 47, WP-180 limit (iii) option (c); omitted when 0
note: cmdline skipped by macro[ (top 20 of <n>)]: <name>=<groups>, …    top 20 root macros by groups descending, macro name ascending on ties (N-g1); `(top 20 of <n>)` shown only when more than 20 distinct root macros occur
note: cmdline skipped group at <path>:<line>:<column> (<macros, ", ">) in <n> observer(s) (first <main file>)    at most 100, then `note: cmdline skipped group: <n> more (see the report)` (the JSON report holds every site; SF-F2)
stale <display>: still declared under its old name in <main file>
spelling <why>: <path>:<line>:<column>: meant <key, first 16 digits>[, found <name>] (<n> observer(s))
exempt <key, first 16 digits> <reason>: <path>:<line>:<column>[ (not in force)]
instances: <n> edited, <n> refused; a specialisation made only outside the run is not checked
instance <edited|refused> <path>:<line>:<column>: <display of the specialisation>: <displays of the subjects, ", "-separated | another declaration> (<n> observer(s), first <main file>)
residue <category>: <path>:<line>:<column>
not_parsed at residue <dependent|not_compiled>: <path>:<line>:<column> (<n> command(s); <option>)
```

When a rename's post-image fails to parse (`not_parsed`) and an observer's
first error position matches a token the run itself listed as `dependent`
or `not_compiled` residue, the report prints one `not_parsed at residue`
line per matching site (the site, how many commands had their first error
there, and the option that would propose it: `--dependent offer` for
`dependent`, `--db` for `not_compiled`). Report only; it adds no refusal
class and changes no state.

**Names edited on instances** (`docs/wp/WP-139.md` item 3). The
`instances:` heading and its `instance` lines are printed when the edit
set has instances (§6): one line per specialisation seen at a dependent
name the rename decided by row 2 of §9.4, `edited` where the set edits
the name, `refused` where a site refusal stands there (the
specialisations a `mixed_instances` or `instantiated` refusal, or a
`contested` one, was made on: item 5). The heading counts the places.
The observer count is the number of observers whose shard made that
specialisation there. A name edited here is a declared token
(`dependent` piece, §9.4), and its holder is compared with the name
mapped (`spec/digest.md` §8.2, WP-294). Two specialisations with
no key (two local classes, two lambdas) and one display are one record
at a place, their observers counted together: a limit of the report.

They are residue of their own kind: what the run's evidence for the edit
was, and where it stops. They are not `dependent` (§8.4: a name no
instantiation decided), are not in the result's `residue` line, and do
not change the result's state. The reason: the claim verified (§9.6) is
over the run's observers, for every reference, and a specialisation
made only outside the run is the same limit as a direct call of the
renamed entity from a translation unit outside the run, which no state
reports either; every specialisation an observer made is made again in
the post-image and compared (§9.4), so within the claim nothing is left
unchecked: the holder is compared with the name mapped (§9.4). Making it residue of §8.4 would turn every rename of a
member a template calls into `verified_with_residue`, a state that then
says nothing.

The `renamed` line counts the edits some observer claimed, the edits none
judged (0 without `--write-unjudged`), and the residue that is neither a
label nor edited. It counts the edit set's, as the `edit` line does: whether the tree was written is said
by `written`. A `place` line follows for each of the last two, in the residue's order. `<class>` is
`made_operand`, `dropped_argument`, `other`, `received` or `not_classified` for a
`not_compiled` place, and `dependent` or `not_planned` for those. The
`residue` lines are then of labels only.

`finding` lines are the run report of `verify.md` §7, at most 64 groups.
On a `refusal` line, `<display of the subject>` is `Refusal.display` when
present, else the subject's `display` in `EditSet.subjects`, else the
64-digit key id (§6).
Of each other kind at most 200 lines are printed; a list that is cut is
followed by `<kind>: <n> more (slip dump <file of the record>)`. The
records hold every entry. Lines and columns are computed by the command,
from the pre-image file (kept over the write for the files that a report
or an instance has a place in), and for a `spelling` line from the post-image
blob; they are not in the records. A place a report was only attached to
(§4.5) is followed by ` (nearest place)`. A report's message and a
declaration's reason are bytes (§4.5): they are printed with every
invalid UTF-8 sequence replaced by U+FFFD and every control character
below U+0020 by a space, so that a line stays a line; the record keeps
the bytes.

Exit status (`exec.md` §8.5):

| Status | `rename`, `check` | `map` | `reduce` | `apply` |
|---|---|---|---|---|
| 0 | state `verified`, or `verified_by_outcome` or `verified_with_residue` with no reasons other than labels (tokens `not_instantiated`, §8.4) and, for `rename` in a whole run, places no build compiles (§8.4, WP-947), and what `--write` or `--patch` asked was done | every selected observer's shard is `ok` and no run failed | `accepted` | everything asked was done: the tree written, the patch written, or (`--recover`) the tree the pre-image again; whatever state the options given permitted |
| 1 | `not_verified`, `verified_with_residue` or `verified_by_outcome` with a reason other than a label, or `refused`; or a state that does not permit the write that was asked | a shard is not `ok`, or a run failed | `refused` | refused, nothing written: the result does not permit it, or the write or the patch was refused (§7.2, §7.3 step 1 or 4; a stale file included) |
| 2 | usage | usage | usage | usage |
| 3 | input error: as `parse`; a shard without the request; a stale file; a store with a journal; a transform that does not compile | the same | the same | an error: as `parse`; a store with a journal; a failed operation; `--recover` with a file it had to report, or a journal it refuses |
| 4 | `incomplete` | — | — | — |

For `rename` and `check`, a `verified_with_residue` result written under
the options that permit it exits with status 1: the command did what was
asked and has something to report; one whose only residue is tokens
`not_instantiated` exits 0, as a mention does (WP-294). `apply`'s status says what apply did,
not the result's verdict: status 1 never means that something was
written, and a result written under the options that permit it exits 0
(its state is the `state` line). `map`'s status is `parse`'s (`exec.md` §8.5), with a failed
run counted like a shard that is not `ok`; `reduce` runs after either.

**Standard error on write/patch refusal** (`N-E2`, `N-F4`, `N-F5`, `N-g3`).
When `rename` or `apply` refuses `--write` or `--patch` because the result's
state does not permit it with the options given, it prints to standard
error:

```
slip: result <result id>: its state `<State>` (<causes, ", ">) does not permit `<--write|--patch>` with the options given; nothing was written
```

or, when `<causes>` is empty, without the parenthesised list:

```
slip: result <result id>: its state `<State>` does not permit `<--write|--patch>` with the options given; nothing was written
```

where `<causes>` lists every concrete count or reason that blocked the
action:

- for `not_verified`: any non-zero among `mismatch <n>`, `not_parsed <n>`,
  `stale <n>`, `spellings failed <n>`, and `tokens failed <n>`, plus:
  - in `rename` (which has the verify run's in-memory `Report`), any
    non-zero among `ownership conflicts <n>`, `ownership unkeyable <n>`,
    and `ownership pending <n>`;
  - in `apply` (which has no in-memory `Report`), `ownership pending <n>`
    when non-zero and the result's declaration has a namespace rule
    (`verify.md` §9.3, WP-290; read as having one when the store cannot
    give the declaration) — counted by reading section 44 only from the **latest
    verify run of the round** (`store.latest_run_of_round`) among its
    accepted `ok` verify shards matching the result's
    `(declared, overlay, round)` binding — and otherwise `ownership check`
    when no other cause applied (`apply` does not print
    `ownership conflicts <n>` or `ownership unkeyable <n>`);
- for `incomplete`: any non-zero among `unverifiable <n>`,
  `never_parsed <n>`, `failed <n>`, `unparsed <n>` (unless
  `--allow-unparsed`), `failed_runs <n>`, or `verify incomplete` when the
  verify phase did not finish;
- for `verified_with_residue` and `verified_by_outcome`: `residue <n>` (entries that are not labels, §8.4, unless
  `--allow-residue`), `partial selection` (unless `--allow-partial`), and
  `error_reports <n>` (unless `--allow-errors`);
- for `verified`: `partial selection` (unless `--allow-partial`) and
  `error_reports <n>` (unless `--allow-errors`);
- for `refused`: `edit set refused`.

When the state permits the action but the tree or patch write itself is
refused (§7.2, §7.3), standard error carries:

```
slip: refused <name>: <detail>; nothing was written
```

### 10.6 The transform run record

Kind `RUNT`, version 1, not deterministic. One per `map`, `rename` or
`check` invocation, published when the command ends, also when it is
interrupted after the map phase began. One required section `run` (id 1):

```
TransformRun := tool_slip: str, tool_kiln: str
                plan: digest, round: uv, transform: digest
                edits: opt<digest>, declared: opt<digest>, overlay: opt<digest>, result: opt<digest>
                started_unix_ns: uv
                wall_ns: uv                    the whole command
                steps: list<Step>              in the order run

Step := name: StepName
        wall_ns: uv
        cpu_ns: uv                             of the coordinator process during the step; 0 if unknown
        peak_rss: uv                           of the coordinator process at the end of the step, bytes; 0 if unknown
        run: opt<digest>                       map, verify: content id of the phase's run record (model.md §9)

StepName := plan = 0 | map = 1 | reduce = 2 | apply = 3 | verify = 4 | scan = 5 | conclude = 6 | write = 7
          | load = 8                           compiling the transform unit in the coordinator
```

The phases' own run records (`model.md` §9) are written as before, with
their `phase` and `round`. The harness reads wall time and memory of a
transform from this record and from the two it names
(`harness.md` §6.5). A round is taken from the moment its first record or
shard directory exists (§8).

## 11. What M2 leaves out

| Not in M2 | Where |
|---|---|
| Running a transform written in C++: the host, the subject over Kiln, the map task with a script | M3 (`api.md`, `docs/wp/WP-080.md` to `WP-096.md`). The formats and steps of this file already carry what it produces |
| Created and removed files; inserted declarations; `created` and `removed`; exposing insertions in `api.md` | later versions of `api.md` (insertion claims in `SHRD`/`EDTS`/reduce/apply/overlay landed in WP-174) |
| Edits in macro bodies (landed: the migration's, WP-373; the rename's, WP-1103); accepting a changed stringised argument; coverage by byte range | M4 (`spec/macros.md`, KR4) |
| Requalifying a name that would resolve differently; spelling candidates | M4 |
| Repair rounds | M4 |
| Rename of types, fields, enumerators, namespaces, concepts, parameters and locals | after Kiln's written-reference stages 3 to 5 |

M2's own producer, the native rename, makes no copy piece, no nested
edit, no group and no report. Reduce and apply implement them in M2 all
the same, tested with shards written by hand, so that M3 adds a producer
and nothing under it.

## Tests

- `crates/slip_model/tests/edits.rs` — §3, §4: round trips of `TRFM` and
  of the `edits` section, binary and JSON, with every kind of piece, a
  group, a report with and without a place, a `changed` entry, a rule, a
  failure; every invariant of §4.7 with its offset and path.
- `crates/slip_model/tests/editset.rs` — §6, §7.1, §8.5, §10.6: round
  trips and invariants of `EDTS`, `OVLY` (with obligations), `RSLT`,
  `RUNT`.
- `crates/slip_reduce/tests/reduce.rs` — §5, §6.2 over shards written by
  hand: selection through links (a chain, a diamond, an unselected
  candidate); each refusal of §5.2; every row of §5.4's first table; file
  disagreement in `files`, in `inputs` and in a copied file; unparsed
  observers; a failed run; the declared changes of §6.2, with a `changed`
  entry in force and one whose edit was rejected; `rule_conflict` both
  ways, for namespaces too (two namespace rules of one target refused,
  one accepted); an identity rule as an `Input` error; `no_edit`.
- `crates/slip_reduce/tests/pieces.rs` — §5.3, §5.4, §5.5: strict
  identity (the same text as a literal, as a spelled piece, with another
  key: `divergent`); crossing edits; an edit crossing a copied range; an
  edit within, equal to, and around a copied range; the exchange of two
  ranges with an edit inside one; a wrap with an edit inside; `cyclic`
  with one edit and with two; `buried`, alone and repeated (an edit
  carried only by an edit that is itself rejected).
- `crates/slip_reduce/tests/groups.rs` — §4.4, §5.5: a group seen whole
  by one observer and in part by another; two groups joined by a third
  observer; a rejected member rejects the group and not its neighbours;
  an `indivisible` request; the `groups` list of the set.
- `crates/slip_reduce/tests/order.rs` — §1 rule 3, §5.3, §5.6: for
  generated claim sets (fixed seed), the edit set is byte-identical under
  every tested permutation of observer completion, every `fan_in` from 2
  to 64 and every thread count; one site claimed by ten thousand shards
  with `fan_in` 2 stays within a stated memory bound.
- `crates/slip_apply/tests/splice.rs` — §7.1: splicing at the start, the
  end, adjacent ranges; CRLF, a byte-order mark, no final newline, invalid
  UTF-8, an empty file; a stale file; an edit set that changes nothing
  (an entry with `post` equal to `pre`).
- `crates/slip_apply/tests/compose.rs` — §7.1: the text of a range with
  edits inside it; the exchange; the wrap; a copy from another file; one
  edit carried to three places and its three obligations; an obligation's
  range for a spelled piece after a copy of unknown length; a chain of
  copies a thousand deep (no stack overflow); a doubling chain that is
  `too_large` without being built; a cycle and a buried edit given by
  hand are `Invalid`.
- `crates/slip_apply/tests/patch.rs` — §7.2: the patch applied by
  `patch(1)` gives the post-image (skipped where there is no `patch`).
- `crates/slip_apply/tests/write.rs` — §7.3: a failure injected at every
  operation of steps 1 to 5 leaves every file wholly pre or wholly post
  and `recover` returns the tree to the pre-image; a hard link, a
  read-only directory, a file changed between the checks; an entry with
  `post` equal to `pre` is not touched.
- `crates/slip_refactor/tests/rename/` — §9, one directory per case over
  a small tree of files (`slip_kiln::tree`; a snippet's buffer is not a
  file and has no range to claim): each row of §9.3 with its piece, each
  row of §9.4 with its `changed` entry, each flag of §9.5, the tiers of
  §2.2, votes (§4.3), a token whose two derivations have different
  origins.
- `tests/transform/rename/` — §8, §9, §10 through the executable
  (`harness.md` §6): the cases above end to end with their post-images,
  reports and exit statuses; the oracles of `harness.md` §6.4.
- `crates/slip_cli/tests/stages.rs` — §10.2 over a store of shards
  written by hand: `reduce` (ids, lines, statuses), `apply --result` with
  a result of each state and each `--allow` option, `apply --recover`, a
  store with a journal.
- `crates/slip_cli/tests/rename.rs` — §10: usage, the output lines, exit
  statuses including 4, `map` and `check` as stages, `rename` end to end.
- `crates/slip_cli/tests/tasks.rs` — §8.1, §8.3, §10.3: the map job of a
  transform and the verify job through an overlay, as tasks.
- `crates/slip_kiln/tests/sites.rs` — §2.2, §2.3: each tier, each reason
  and the order of reasons; the range of each kind of refusal.
- `crates/slip_kiln/tests/written.rs` — §9.7: the written references and
  the declaration names of a unit (`docs/wp/WP-067.md`).
- `crates/slip_kiln/tests/scan.rs` — §8.4: identifiers, mentions, raw
  strings, line splices, text in skipped groups.
- `crates/slip_kiln/tests/overlay.rs` — §7.1 "Parsing through an
  overlay": the main file, a header by two spellings, an edit that adds
  an `#include`; `inputs` shows the post-image digests.
- `crates/slip_exec/tests/objects.rs` — §8, §10.4: the store's new
  files, blobs and their check, the next round, the journal's refusal.
- `crates/slip_verify/tests/conclude.rs` — §8.5: every row of the state,
  in order, and what each state permits under each `--allow` option.
- `crates/slip_script/tests/shard.rs` — §4.8 (M3, `docs/wp/WP-092.md`):
  a run output to the section and back loses nothing.

## Open questions

- **What `api.md` lacks that a native producer has** (§4.8): a way to
  say `keep` (`api.md` §7.3 rule 7), to say `refuse` with a
  reason at a place the transform could not edit, and to tie entities
  together across observers (subjects, links, selection). A rename
  written against `api.md` version 0 is therefore weaker than the native
  one in exactly the cases reduce decides: a virtual family seen in
  parts, a name that one observer resolves to something else.
- **Comparing a pattern mapped, two-sided** (§9.4): WP-294 compares the
  holder of a declared dependent token with the name mapped where the
  post-image's rows all bind a renamed subject (`spec/digest.md` §8.2).
  It does not compare a row before with the row after (what the name
  bound before is not read when the group sums are equal, verify §5.2
  step 3); where no unit writes the reference and the outcome is equal,
  the difference is not seen (`spec/landed/edits/WP-154.md` §6.2, "It is
  one-sided"). The watched rows (section 37) are the format for it.
- **A stringised argument.** A renamed name inside an argument that the
  macro also stringises (`EXPECT_EQ(f(x), 1)`, `assert` with assertions
  on) changes a string literal, and the unit that holds it is `changed`.
  M2 reports the mismatch and does not verify. Accepting it soundly needs
  the literal to be digested as "the spelling of these argument tokens",
  which needs the preprocessing record (KR4, M4).
- **Probing every observer** (§8.2) costs a parse per observer per run
  even for a rename confined to one file. Proposed: the map-phase walk
  writes a Bloom filter over the key ids of the observer's units into its
  shard; an observer whose filter has none of the rules' keys, and that
  read no overlay file, is `unchanged` without a job. A filter has no
  false negative, so the trusted statement "this observer does not have
  the entity" stays trusted. Size and hash count to be chosen from the
  corpus's unit counts.
- **No fixed point** (§5.5). After a group is rejected, sites that
  crossed only its sites could be accepted, and an edit whose container
  was rejected for `buried` may or may not have been worth keeping. Not
  done: the order of rescue would have to be specified, and a rejected
  group is reported, not lost.
- **A whole run that produces no edit** is `refused` with `no_edit`
  (§5.5), and exits with status 1. For a script whose job is to report,
  not to edit, that is the wrong word.
- **Rules of a script are unconditional** (§4.5): `expect_renamed` has
  no place, so nothing ties it to an accepted edit. If its edits are
  rejected the run is not verified, which is safe and unhelpful.
- **`name_taken` is cautious**: an overload of a different signature
  already named `new_name` in the scope makes a legal program and may or
  may not change overload resolution. Verification would decide; the
  flag refuses first. Whether to drop the flag and let verification
  speak.
- **Selecting one overload** (`--signature`), a member of an unnamed
  namespace (which needs the main file as part of the target), and
  matching through inline namespaces (`std::f` for `std::__1::f`).
- **Identifiers outside the basic character set** in `target` and
  `new_name`, and names written with universal-character-names
  (`not_plain`).
- **Names the linker resolves**: `__attribute__((alias("…")))`,
  `ifunc`, `asm` labels and export lists name an entity by a string that
  a rename leaves stale. The digests are equal and the link fails. A
  rename could flag a subject that any such attribute's string names
  (comparing mangled names); until then only a build finds it.
- **Residue needs the preprocessing record** to say why a token was not
  compiled (skipped group, unsubstituted argument, pasted, a directive).
  Until KR4, `not_compiled` is one category and a test name such as
  `TEST(Suite, f)` is reported beside real leftovers. A script has no
  residue scan at all (§8.4).
- **Ownership by pattern.** `Ownership` is prefixes. Globs and a manifest
  file are wanted for trees where generated and written files share
  directories.
- **Votes are not weighed.** One observer's `keep` against ten thousand
  `replace` rejects the site. That is the conservative reading of D5;
  whether a transform may ask for something else is open.
- **A partial selection** (`--only`) verifies a subset and can never
  show agreement for the rest. Whether `rename` should accept it at all
  outside tests.
- **Rounds are never reclaimed.** Each run adds two shard directories to
  the plan. A store command to drop rounds is wanted.
- **`first` holds 8 observers, `notes` 8 entries** and the default
  `fan_in` is 64; all three are guesses.
- **Budgets of a script** are the defaults of `api.md` §2.5; an option
  to change them, and where it is recorded beyond the request, wait for
  the first transform that needs it.
