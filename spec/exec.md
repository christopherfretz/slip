# exec — running phases: store, jobserver, workers, memory admission

Status: draft (M0). Implemented by `slip_exec` (machinery; does not link
Kiln) and `slip_cli` (wiring). M0 has two phases: **plan** (`spec/cdb.md`)
and **parse**, which is the map phase with a task that only runs the front
end. M1 makes the map task write digests (`spec/model.md` §8.5) and adds
the **verify** phase with the commands `verify`, `declare` and `units`
(§8.4, §8.7 to §8.9). Reduce and apply are added by their milestones.

## 1. Principles

1. **A phase is a function of the plan and the store.** Workers get their
   input from the plan and write their output to the store; the coordinator
   keeps no state that cannot be rebuilt from the two.
2. **One observer, one process at a time.** An observer's work runs in a
   worker process, so its memory is returned to the system, a crash costs one
   observer, and its peak memory can be measured.
3. **Memory is the limit, not cores.** A job starts only when there is a CPU
   token *and* its memory estimate fits (§6).
4. **A shared machine.** Slip takes CPU tokens from the make jobserver when
   there is one (§3), returns them on every exit path including signals (§7),
   and never exceeds its memory budget on purpose.
5. **No failure is silent.** Every observer in the plan ends the phase with a
   shard, whose status says what happened (§5.4).

## 2. The store

`--store <dir>` (default `.slip` in the current directory).

```
<store>/
  VERSION                                   the text "2\n"
  plans/<plan id>.plan                      PLAN containers, named by content id
  declared/<declared id>.decl               DECL containers (spec/verify.md §2), named by content id
  existing/<declared id>                    ExistingRecord staleness metadata (WP-172 Stage 2)
  shards/<plan id>/<phase>.<round>/<observer id>.shard
  runs/<plan id>/<phase>.<round>.<started_unix_ns>.run
  logs/<plan id>/<phase>.<round>/<observer id>.<attempt>.log     worker stderr, kept only for failed attempts
  tmp/                                      files being written
  tmp/<pid>.d/verify-pre-<nonce>/<request id>   optional judge pre-image (§5.2 of spec/verify.md)
```

Ids are 64 hexadecimal digits (`spec/model.md` §3); `<phase>` is `map` or
`verify`; `<round>` is decimal, 0 for the first.

A run of a transform (M2) adds the directories and files of
`spec/edits.md` §10.4 (`transforms/`, `edits/`, `overlays/`, `results/`,
`blobs/`, the transform run records under `runs/`, and `write.journal`).
Everything in this section holds for them: they are published by rename,
never written in place, and a command that does not know them leaves them
alone. The one exception is `write.journal`, which, like `lock`, is
created exclusively under its final name and written and synced there
(§2.1 "The journal"). A store that holds `write.journal` has an unfinished write of the
working tree, and a command that opens it exclusively refuses to run
(`spec/edits.md` §7.3).

Only the exclusive store holder can enable pre-image snapshots. It creates
the directory under its scratch space with the nonce of the current lock.
Shared workers read the lock to find that directory. They skip snapshots
if it is absent. Scratch cleanup on close or on a signal removes the
entries. After a crash the usual stale scratch cleanup applies. A new
lock cannot use an old directory by process id alone.

Each entry is private to the producing executable. Its request id is defined by `spec/verify.md` §5.2. Its bytes are the completed Kiln
snapshot followed by the 32-byte content digest of the raw request id
and snapshot concatenated in that order. The writer publishes both in
one rename. Removing any or all entries costs another pre-image parse on
the next request. The cache is optional and creates no round.

A run of a transform takes a round of its own for both of its phases
(`spec/edits.md` §8): one more than the greatest round the plan has
taken, and at least 1. A round `r` is taken by a shard directory
`shards/<plan>/map.<r>/` or `verify.<r>/` (a directory: a file of that
name takes nothing) or a transform run record `transform.<r>.<ns>.run`,
`r` and `ns` in canonical decimal. Round 0 is therefore never a
transform's: it is the round of `slip parse`, and of the pre shards of
`slip verify`. A round number is not reused while anything of a later
round remains, and `slip verify` refuses a round that a transform's run
took (§8.7).

- **Publishing.** A file is written under `tmp/` with a name unique to the
  writing process and moved to its final name with one rename. A reader never
  sees a partial file. If the final name exists, the rename replaces it.
  A run record is published only under the plan, phase, round and start
  time it names (`spec/model.md` §9); any other is `Invalid`.
- **Opening.** A store whose `VERSION` is missing is initialised if the
  directory is empty or absent, and otherwise refused (`Input` error): Slip
  does not write into a directory it does not recognise. A `VERSION` other
  than `2` is refused; a store of version `1` was written by an earlier
  Slip, whose lock does not follow §2.1, and is refused saying so.
- **Locking.** A command that runs a phase opens the store *exclusively*:
  it creates `<store>/lock` exclusively, holding its process id and the
  nonce of its take in decimal, a space between, and a newline. If the
  file exists and its owner is alive (`/proc/<pid>` exists; where there is
  no `/proc` the owner is taken to be alive), the store is busy: an
  `Input` error naming the process and the lock file (or, when openers met
  each other's claims until they gave up, saying that the store was
  contended and to try again). A
  lock whose owner no longer exists is taken over, and so is a lock left
  empty or without its newline by an opener that died while writing it;
  openers decide this one at a time, through their claims (§2.1 "The
  lock"). Every other command, and
  every worker, opens the store *shared*: no lock; it only reads and
  publishes, which is safe beside a running phase. The lock is removed on
  every exit path its owner controls (§7).
- **Cleaning.** `tmp/` entries are removed by the process that made them, on
  every exit path it controls. The coordinator, which holds the store
  exclusively, removes the entries of each of its workers, directories
  included, when it reaps that worker (whatever ended it: an exit, a crash,
  a kill for a memory cap, pressure or the time limit, §5.4, §6) and when
  it gives up on it after killing it (§7); so a phase that returns leaves
  no entry of its workers. Other stale entries (from a killed process),
  directories included, are removed when the store is opened exclusively.
- **Scratch.** A process that needs temporary files of its own (a worker,
  for what the front end writes) keeps them in the directory
  `tmp/<process id>.d/`, which is a `tmp/` entry like any other.
- **Path.** The store's path is made absolute when it is opened; that is the
  path a `Job` carries (§5.2), so a worker never depends on its process
  working directory.

### 2.1 Store rules

- **Root.** `open` makes the directory absolute against the current
  directory (`std::path::absolute`: not canonicalised, symbolic links
  kept), so `root()` and a `Job.store` made from it stay valid whatever
  the worker's process working directory is.
- **Opening.** `VERSION` must be exactly the bytes `2\n`; anything else
  (including `2` without the newline) is `Version` with the text, lossily
  decoded; for `1\n` the message says that an earlier Slip wrote the
  store (its lock was published by a link and held `<pid>\n`: it does not
  share §2.1 "The lock" with this Slip, so the two must never take one
  store's lock) and to use a new store. If such a store holds a name
  `write.journal` (of any type), the error is `EarlierUnfinishedWrite`
  with its path instead: the message says an unfinished write of the
  working tree is recorded there, to finish it with `slip apply
  --recover` of the Slip that wrote it (an earlier one), then to use a
  new store. Of a version-1 store nothing is read beyond `VERSION` and
  the existence of that name, and nothing is written or removed, by any
  opener (`open_for_recovery` too). Version 2 is the first with
  claims and nonces (WP-161). A missing `VERSION` in an absent or empty directory initialises
  it, in both access modes: `tmp/`, `plans/`, `declared/`, `shards/`,
  `runs/`, `logs/` are created, then `VERSION` is published (a `tmp/` file and a rename)
  last, so a directory with `VERSION` is complete. A non-empty directory
  without `VERSION`, or a path that is not a directory, is `Unrecognised`.
- **`tmp/` names.** A file being written is `tmp/<pid>.<t>.<n>.tmp`, `n`
  a process-wide counter and `<t>` the process's token (the time of its
  first temporary, in nanoseconds since the Unix epoch, decimal); the
  scratch directory is `tmp/<pid>.d`; an exclusive opener's claim
  (§2.1 "The lock") is `tmp/<pid>.<t>.<n>.claim`, `n` from the same
  counter. Every entry the store makes starts
  with `<pid>.`, `<pid>` in canonical decimal, which is what stale
  cleaning and `remove_entries_of` read. The token makes a temporary's
  name one that no later process with the same pid makes again. The
  store makes no hard link (`spec/harness.md` §11): every name it makes
  is created (`create_new`) or renamed to.
- **Which reads are checked** against the name they were read by
  (`spec/landed/harness/WP-159.md`, the audit): a blob against its
  content digest (`read_blob`); a request, an edit set, an overlay and a
  result against their content id (every reader of `read_object`); the
  declared changes of a verify job (the worker) and those read by
  `check --declared <id>` against their content id; a plan read by
  `--plan <id>` (every command that takes it) against its content id: a
  difference is the `Input` error `<path>: the file's content id is not
  its name`; a map shard read by a verify job, by `verify` and `check`
  (`read_map_shard`) and by reduce against the observer, phase and round
  it was read for, and a shard named by a worker's `Done`, and by
  `verify`'s own report of its shards, against the content id the job
  reported. Not checked against a name, and why none can mislead: the
  map shards `slip map` counts failed runs in are decoded and counted
  only (a shard of another observer, phase or round counts as that
  observer's outcome in a count printed for the user; nothing is
  decided from it, and every reader that decides compares the shard's
  header with the name, above); run records are decoded and their
  `plan`, `phase` and `round` compared by `selected_of_round` with
  those it was read for, a difference refused; `verify` asks only
  whether a map run record exists, and the pool's memory hints (the
  peaks of earlier records) only size admission, which the memory
  caps bound whatever the hint (§6); `write.journal` is
  decoded whole, its digest checked (§2.1 "The journal"), and compared
  with the write of its overlay by `apply --recover`; the lock is parsed
  as a pid and a nonce. None of these can be misled by the hazard of
  `spec/harness.md` §11: the store makes no hard link.
- **Publishing validates.** `publish_plan` requires a valid `PLAN` file and
  names it by its content id; `publish_declared` a valid `DECL` file,
  named by its content id (the directory `declared/` is made when the
  store is initialised and, for a store initialised before it existed, by
  the first `publish_declared`); `publish_shard` a valid `SHRD` whose header
  names the observer, phase and round given; `publish_run` a valid `RUNR`
  whose `plan`, `phase`, `round` and `started_unix_ns` are the ones given.
  Anything else is `Invalid` and nothing is written. The `read_*`
  methods, `latest_run` and `runs_newest_first` return the bytes unvalidated; `None` when the
  file does not exist. Files are not `fsync`ed, except the lock and
  the journal (below).
- **The lock** holds `<pid> <nonce>\n`: the holder's process id and the
  *nonce* of its take, 64 random bits drawn for each take, both in
  canonical decimal. A take is known by its nonce, not by the store's
  path, which can have many spellings (a symbolic link, a bind mount, a
  case-insensitive file system): each process keeps a registry of the
  nonces of the takes it holds, under a process-wide mutex that makes its
  takes one at a time. The lock is created exclusively under its final
  name (`create_new`), then written and synced there: no link, no
  rename. So it exists for a while without its whole line (a *partial*
  lock: no newline, and a prefix of a line: empty, one to ten digits, or
  those digits, a space, and up to twenty digits), and forever so if its
  creator dies in between. Who may look at it, and act on it, is decided
  first by **claims**. An exclusive opener `P` takes it in rounds (at
  most 8), each:
  1. **Claim**: create `tmp/<P>.<t>.<n>.claim` (`create_new`, empty).
  2. **Look for others**: list `tmp/`; a claim of another pid that is
     alive is a *contender*: `P` removes its claim, waits (a few
     milliseconds drawn at random, the bound growing with the round;
     not after the last round), and
     starts the next round. The claims of this process's own pid are not
     contenders (an earlier process with this pid is dead; this
     process's own takes are one at a time, under the mutex).
  3. **Read `lock`** (`P` is now *inside*):
     - absent: go to 4;
     - `<Q> <N>\n`: if `Q` is `P`'s pid and `N` is in this process's
       registry (a take of this process holds it, perhaps through another
       spelling of the path), or `Q` is another pid that is alive,
       `Busy` naming `Q`; otherwise (`Q` dead, or `Q` this process's pid
       with a nonce it does not hold: a take whose close could not remove
       it, or an earlier process with this pid) it is stale: remove
       `lock`, go to 4;
     - `<Q>\n`, the form before nonces: if `Q` is `P`'s pid, `Busy`
       naming it (never taken back: a take of this process can not be
       told from another's); if `Q` is another pid, as above;
     - partial: stale, removed, go to 4;
     - anything else: `Io` (`InvalidData`), the lock left alone.
  4. **Create**: `create_new` `lock`, write `<P> <N>\n` with the take's
     fresh nonce `N` (one not in the registry), `sync_all`. If the name
     exists (created since step 3 read it as absent: by an opener that
     does not follow these rules, or a read the file system got wrong),
     the round ends and the next begins. If the write or the sync fails,
     `lock` is removed and the error returned.
  5. **Leave**: remove the claim. `P` holds the lock; `N` goes into the
     registry.

  Every path out of a round removes `P`'s claim (step 2, a `Busy`, an
  error, step 5). A removal that fails leaves the claim, a contender to
  the others until `P` ends, even after `P` has closed the store; if it
  is step 5's, `P` removes the lock it just made and returns the error
  (`Io`) rather than hold the lock so. After 8 rounds `P` is `Busy`: naming
  the lock's holder if the lock then reads a whole line of a live pid,
  else with no holder (`StoreError::Busy { holder: None }`: the rounds
  met contenders; the message says the store was contended and to try
  again; the command does not retry by itself). A claim whose pid has
  since been taken by a live process is a contender until that process
  ends.

  **Why two openers never both hold the lock**, under three assumptions:
  *(L)* the store is on a file system where an operation that has
  returned is seen by every operation that starts after it, in any
  process of the host (creation, removal, a read by name and a listing of
  `tmp/`; the rows `create-new-read` and `create-new-xproc` of `cargo
  xtask fscheck`, `spec/harness.md` §11.2; an `fsync` the mount does not
  pass through to the host's disk is outside (L) and not addressed,
  §11.4); *(P)* `/proc/<pid>` tells a
  live process from a dead one; *(S)* every exclusive opener of the store
  is a Slip that follows these rules (a store of version 2 is opened by
  none other: an earlier Slip refuses it, and this one refuses version
  1), and within one process every take is registered under the mutex
  from its step 5 until its close removes it from the registry:
  - *(Inside is one at a time.)* `P` is inside from its listing (step 2)
    to the removal of its claim. Its claim exists from step 1 until then.
    If `P` and `Q`, both alive, were inside at once, say `P` listed
    first: `Q` listed after `P`'s claim was created and before it was
    removed, so `Q`'s listing showed it, with `P` alive, and `Q` did not
    go inside. A process that dies inside does nothing more. (Two takes
    of one process are never inside at once: the mutex.)
  - *(A lock is made only inside, and is whole when its maker leaves.)*
    `lock` is created only at step 4. Its maker leaves (step 5) only
    after its line is written and synced, so a lock read inside that is
    partial has a maker that is dead, or that failed and returned an
    error (it removed the file, or tried to): no take holds it.
  - *(A held lock is never removed by another take.)* While the take
    `(H, N)` holds, `lock` is its file and reads `<H> <N>\n` (nothing
    writes a lock after its step 4; only its close and step 3 remove
    one, and the close removes only a lock that reads its own line). An
    opener inside reads `<H> <N>\n`: in another process, with `H` alive,
    it is `Busy`; in `H`'s own process, `N` is in the registry, so it is
    `Busy` too. So step 3 removes a lock only when no take holds it, and
    an opener that creates it at step 4 is the only holder.

  **After a crash at any one step**, the next opener alone takes the
  lock: a dead process's claim is not a contender; a partial lock, or a
  dead pid's, is stale to whoever is inside next; a take this process
  left (its close read the lock as absent, or could not remove it) is
  stale to this process's next exclusive open, through any spelling of
  the path, and `Busy` naming this process to the others until it exits.
  Two live openers that see each other's claims both wait and retry; one
  of them, or both, can end `Busy` with no holder while the store is free
  (never both holding); the next open finds it free. A dead process's
  claim whose pid a live process has since taken, or a stale lock's, is
  a contender, or a live owner, until that process ends.
- **The journal** (`write.journal`, `spec/edits.md` §7.3) is created
  exclusively under its final name (`create_new`: an existing journal
  is `AlreadyExists` and nothing changes), written, synced, and the
  store's directory synced (`publish_journal`); `remove_journal`
  removes it and syncs the directory; `read_journal` reads it. Its
  format declares its total length under a check of its own, and carries
  its digest (`spec/edits.md` §7.3 step 2), so a journal cut short by a
  crash is told from a whole one and from a damaged one.
- **Stale cleaning** (exclusive open, after the lock is taken): every
  `tmp/` entry whose name starts with `<pid>.` for a process that does not
  exist is removed, directories recursively. Entries of live processes
  (shared writers beside the phase) and names not of that form are kept.
- **The entries of one process.** `remove_entries_of(pid)` removes every
  `tmp/` entry whose name is `<pid>.…` with `<pid>` the canonical decimal
  of `pid`, directories recursively, in either access mode, except claims
  (`<pid>.….claim`): a claim is removed by its owner, or by stale
  cleaning once its pid is dead, since the pid may already be a live
  opener's whose claim the lock relies on. The caller vouches that the
  process is gone: `/proc` is not consulted. This
  process's own id is a no-op. No `tmp/`, or an entry that vanishes
  meanwhile, is not an error; any other failure is returned (the first
  one) after the remaining entries have been tried.
- **Closing.** `Drop` and `cleanup_on_signal` run the same cleanup: mark the
  store closed, remove the `tmp/` files it has open, remove its scratch
  directory recursively if `scratch_dir` was called on it, and remove
  `lock` if it holds it *and* the file still reads the line of its take
  (its pid and its nonce), then drop the nonce from the process's
  registry (under the mutex of the takes, so that no take of this process
  sees it in between). A lock read as absent, or another take's, is left
  as it is; one this process left is taken by its next exclusive open
  (§2.1 "The lock", step 3).
  Errors are ignored; it never panics; it is idempotent. Once closed, a
  store refuses to create `tmp/` files or the scratch directory (`Io`,
  `Interrupted`). `tmp/` files are created under the same mutex the cleanup
  takes, so none is created after the cleanup and left behind.
- **`find_plan`** returns, ascending, the ids of `plans/<64 hex>.plan`
  files that start with the prefix. A prefix that is longer than 64 or not
  lower-case hexadecimal matches nothing; the empty prefix matches all.
- **`latest_run`** considers `runs/<plan>/<phase>.<round>.<ns>.run` names
  with canonical decimal `round` and `ns` only; the greatest `ns` wins, then
  the greatest `round`. `runs_newest_first` gives all of them in that order. It
  lists the names once and reads a record when it is reached; one that is gone
  by then is `None`.
- **Logs.** `log_path` creates the parent directories, not the file.
  `remove_log` of an absent log succeeds.

### 2.2 Interface

`slip_exec::store`:

```rust
pub const VERSION_TEXT: &str = "2\n";
pub fn phase_name(phase: Phase) -> &'static str;            // "map", "verify"
pub enum Access { Exclusive, Shared }
pub enum StoreError { Unrecognised(PathBuf), Version(String), EarlierUnfinishedWrite(PathBuf), Busy { holder: Option<u32>, lock: PathBuf },
                      Invalid(String), Io { path: PathBuf, error: io::Error } }   // Display, Error
pub struct Store;   // Drop: §2.1 "Closing"
impl Store {
    pub fn open(dir: &Path, access: Access) -> Result<Store, StoreError>;
    pub fn root(&self) -> &Path;                                  // absolute
    pub fn scratch_dir(&self) -> Result<PathBuf, StoreError>;     // <root>/tmp/<pid>.d, created, idempotent
    pub fn remove_entries_of(&self, pid: u32) -> Result<(), StoreError>;
    pub fn plan_path(&self, id: &Digest) -> PathBuf;
    pub fn shard_path(&self, plan: &Digest, phase: Phase, round: u64, observer: &Digest) -> PathBuf;
    pub fn run_path(&self, plan: &Digest, phase: Phase, round: u64, started_unix_ns: u64) -> PathBuf;
    pub fn publish_plan(&self, bytes: &[u8]) -> Result<Digest, StoreError>;
    pub fn read_plan(&self, id: &Digest) -> Result<Option<Vec<u8>>, StoreError>;
    pub fn find_plan(&self, hex_prefix: &str) -> Result<Vec<Digest>, StoreError>;
    pub fn declared_path(&self, id: &Digest) -> PathBuf;
    pub fn publish_declared(&self, bytes: &[u8]) -> Result<Digest, StoreError>;
    pub fn read_declared(&self, id: &Digest) -> Result<Option<Vec<u8>>, StoreError>;
    pub fn publish_shard(&self, plan: &Digest, phase: Phase, round: u64, observer: &Digest, bytes: &[u8]) -> Result<Digest, StoreError>;
    pub fn read_shard(&self, plan: &Digest, phase: Phase, round: u64, observer: &Digest) -> Result<Option<Vec<u8>>, StoreError>;
    pub fn publish_run(&self, plan: &Digest, phase: Phase, round: u64, started_unix_ns: u64, bytes: &[u8]) -> Result<PathBuf, StoreError>;
    pub fn latest_run(&self, plan: &Digest, phase: Phase) -> Result<Option<Vec<u8>>, StoreError>;
    pub fn runs_newest_first(&self, plan: &Digest, phase: Phase) -> Result<impl Iterator<Item = Result<Option<Vec<u8>>, StoreError>>, StoreError>;
    pub fn log_path(&self, plan: &Digest, phase: Phase, round: u64, observer: &Digest, attempt: u64) -> Result<PathBuf, StoreError>;
    pub fn remove_log(&self, plan: &Digest, phase: Phase, round: u64, observer: &Digest, attempt: u64) -> Result<(), StoreError>;
}
pub fn cleanup_on_signal(store: &Store) -> impl FnOnce() + Send + 'static;
```

Every `StoreError` is an `Input` error of the command (§8.5, status 3).

For a transform's run (M2; the files are `spec/edits.md` §10.4):

```rust
pub enum Object { Transform, EditSet, Overlay, Result }      // transforms/*.trfm, edits/*.edts, overlays/*.ovly, results/*.rslt
impl Store {
    pub fn publish_object(&self, object: Object, bytes: &[u8]) -> Result<Digest, StoreError>;   // fully validated; named by content id
    pub fn read_object(&self, object: Object, id: &Digest) -> Result<Option<Vec<u8>>, StoreError>;
    pub fn find_object(&self, object: Object, hex_prefix: &str) -> Result<Vec<Digest>, StoreError>;   // as `find_plan`
    pub fn object_path(&self, object: Object, id: &Digest) -> PathBuf;
    pub fn publish_blob(&self, bytes: &[u8]) -> Result<Digest, StoreError>;                    // blobs/<content digest>
    pub fn read_blob(&self, id: &Digest) -> Result<Option<Vec<u8>>, StoreError>;               // `Invalid` if the bytes do not hash to `id`
    pub fn blob_path(&self, id: &Digest) -> PathBuf;
    pub fn next_round(&self, plan: &Digest) -> Result<u64, StoreError>;                        // §2: greatest round taken + 1, at least 1
    pub fn is_transform_round(&self, plan: &Digest, round: u64) -> Result<bool, StoreError>;   // the round has a transform run record
    pub fn publish_transform_run(&self, plan: &Digest, round: u64, started_unix_ns: u64, bytes: &[u8]) -> Result<PathBuf, StoreError>;
    pub fn latest_run_of_round(&self, plan: &Digest, phase: Phase, round: u64) -> Result<Option<Vec<u8>>, StoreError>;
    pub fn journal_path(&self) -> PathBuf;
    pub fn publish_journal(&self, bytes: &[u8]) -> Result<(), StoreError>;   // §2.1 "The journal": Io AlreadyExists if one exists
    pub fn read_journal(&self) -> Result<Option<Vec<u8>>, StoreError>;
    pub fn remove_journal(&self) -> Result<(), StoreError>;                  // Io NotFound if there is none
    pub fn open_for_recovery(dir: &Path) -> Result<Store, StoreError>;                         // the one opener that accepts a journal
}
// StoreError gains UnfinishedWrite(PathBuf): an exclusive `open` of a store that holds `write.journal`.
```

`publish_object` **fully validates**: the bytes must be a container of
the object's kind, version 1, that passes `spec/model.md` §5 rule 5
(magic, kind, version, length, trailer, section framing), and a valid
file of that kind as its reader decides (`TRFM` `spec/edits.md` §3,
`EDTS` §6.1, `OVLY` §7.1, `RSLT` §8.5), through
`slip_model::formats::content_id`, which takes bytes, so `slip_exec`
names none of their types. Anything else is `Invalid` and nothing is
written. `publish_transform_run`
**fully validates**: through `slip_model::formats::transform_run_names`
it reads the bytes as `TransformRun::from_bytes` does (`spec/edits.md`
§10.6): the frame of §5 rule 5, no unknown critical section, section
`run` present and decoded to its last field (`steps`) with no byte
after it, every encoding of `spec/model.md` §2; and `plan`, `round` and
`started_unix_ns` must be the ones given. Anything else is `Invalid` and
nothing is written. An object or a blob is named by its content, so
its file is left untouched when it already holds that content (a
regular file with those bytes); anything else at the name (other bytes,
a symbolic link) is replaced by the publish of §2.1, and a directory
there is an `Io` error. Pre-image blobs are published just before the
journal (`spec/edits.md` §7.3), and recovery restores from them.

`latest_run_of_round` is `latest_run` over the names of one round: it is
how `reduce` and `check`, run as stages, find the observers the round's
map phase selected. Neither it nor `latest_run` reads a transform run
record (`transform.<round>.<ns>.run`) as a phase's.

## 3. Jobserver

`slip_exec::jobserver` is a GNU make jobserver client. It is ported from
Kiln's (`kiln/spec/harness.md` "Jobserver") and differs from it as this
section says.

- **Forms.** `MAKEFLAGS` announces a jobserver with a `--jobserver-auth=`
  word (the last one wins) or, without one, a `--jobserver-fds=` word. The
  form `--jobserver-auth=fifo:<path>` is supported. The descriptor forms
  (`--jobserver-auth=R,W`, `--jobserver-fds=R,W`) and every other value are
  not: a process that does not hand its descriptors on on purpose loses them,
  so they reach a child only by luck.
- **The path** names a fifo or a character device. The device is the slave
  side of a pseudo-terminal in raw mode whose master the server holds; a
  server uses one to see each slot that comes back. The path is opened
  read+write, with `O_NOCTTY` (a session leader without a controlling
  terminal does not acquire this one), `O_NONBLOCK` and `O_CLOEXEC`. No
  terminal setting is read or changed: raw mode is the server's part.
- **A token** is one byte read from the path. Its value means nothing.
  Exactly that byte is written back on release, in a write of its own.
- **The implicit token.** The process owns one token that is not in the pool:
  one job may run without reading the path; every further concurrent job
  holds one pool byte for as long as it runs.
- **`-j N`** is an upper bound on concurrent jobs (default: the number of
  cores available to the process). The pool can only lower it.
- **Threads of the process's own** are jobs too. Work that a command does on
  several threads itself (hashing main files, reading map shards, reduce) takes
  the tokens that can be had without waiting, at most `-j` of them, and
  uses one thread for each, at least one. They go back when that work ends.
  `migrate run` reads and reduces the shards of a round and of its judge on at
  most 8, and there it takes tokens until none has come for at least 150 ms.
  No result depends on the number of threads. A measuring aid, not an option: when
  `SLIP_REDUCE_THREADS` names a directory, `migrate run` appends the number of
  threads of each reduce to a file there, and that of each step that reads a
  round's shards to a second one; what cannot be written is dropped.
- **Release** is by `Drop`, on every path: normal completion, error, panic,
  a job killed by a cap or a timeout.
- **No jobserver announced** (no `MAKEFLAGS`, or none of the words above):
  acquisition is free, and `-j` alone bounds parallelism. This is the only
  case in which it is. A run that must not use the jobserver of its
  environment is started without the word.
- **An announced jobserver that cannot be used** (another form, a path that
  is neither a fifo nor a character device, an open that fails): one warning
  that names the word and the reason, and only the implicit token can be
  had, so one job runs at a time.
- **Strict.** With `SLIP_JOBSERVER_STRICT` set (not empty, not `0`), such a
  jobserver is an error instead. `slip` and `cargo xtask` open the path once
  to find out, before any work, and exit with status 3 and 1. The internal
  worker (§5), which has no jobserver, does not look, nor do the `cargo xtask`
  commands that run no jobs: `help`, `jobserver`, and the internal `ci-env`
  and `fscheck-reader`, which are children of a command that has looked.
- **A jobserver that fails later**: end of file or `EIO` (the server ended,
  or hung the terminal up), or any other error of a read or a write. One
  warning. Nothing is read any more. The jobs that run finish. A new job
  gets only the implicit token, never the token of a job that just ended,
  so the run goes on one job at a time. Bytes held when the server ended
  are dropped; there is nobody left to give them to.
- **Exit.** When the last user of a pool is gone, every byte the process read
  has been written back, including one that arrives at that moment for a
  request nobody waits for any more (§3.1). This holds for a normal exit and
  an early error exit; §7 has the interrupted one.
- **Inspection.** `status(fifo)` counts idle tokens without blocking (read
  until the fifo would block, write the same bytes back); `refill(fifo, n)`
  tops the pool up to `n` idle tokens and is only correct while no client
  holds tokens. Both act on a fifo only. For a character device they are an
  error that names the host's own status command as the source: its server
  counts the slots, and would take a byte of theirs for a returned one.

A token is acquired by a helper thread and handed to the scheduler over a
channel, so the scheduler never blocks in a read and can stop waiting when a
job finishes (the implicit token becoming free) or the run is cancelled. A
byte read after the scheduler stopped wanting it is written straight back.

**Limits.**

- A process killed by `SIGKILL` takes the bytes it holds with it. A fifo's
  pool is smaller from then on; a server behind a terminal can count them.
  GNU make 4.4.1 does the same when `SIGTERM` ends it.
- A fifo whose server is gone looks like one whose slots are all in use:
  the run goes on with the slots that come back.
- The value of a byte is kept by Slip, not by every client: GNU make writes
  `+` for each byte it read. A server cannot tell the slots apart by value.
- A character device that is no jobserver is not recognised as such.
  `/dev/null` reads as a server that has ended. `/dev/zero` hands out tokens
  without end, and then `-j` bounds the run.
- The terminal must not be the controlling terminal of Slip's session. If it
  is, and Slip is in a background process group, a read stops the process
  with `SIGTTIN` until it is continued, as it does any program; in an
  orphaned process group, or with `SIGTTIN` ignored, the read is an `EIO`,
  which counts as the end of the server.
- **On a terminal, clients that wait in a blocking read go first.** Linux lets
  such a client hold the terminal's read lock while it waits, and refuses
  every read that does not block. `cargo` waits that way while it compiles
  (not while it runs tests or a program). Slip waits in `poll`. So a
  Slip started beside a compiling `cargo` in one build may run on its implicit
  token alone until that `cargo` ends. Measured with jobs of 5 ms at a load of
  70 to 120, 7 repetitions of 3 or 4 s (3 to 6 with a blocking read): beside
  one blocking reader and 1 slot Slip got 0.01 to 0.24 of the jobs (0.50 with
  a blocking read), beside four and 2 slots 0.03 to 0.12 (0.2), with waits up
  to seconds. Beside GNU make it got 0.36 to 0.48, and three Slip clients
  share evenly. On a fifo there is no such difference. This holds between the
  clients of one server, so inside one build, whose slots bound the total
  either way. Slip keeps its implicit token and goes on one job at a time; no
  slot is lost and no job runs without one.
- Unix only. Elsewhere every announced jobserver cannot be used. Tested on
  Linux; where the system's `poll` does not support a character device
  (macOS, for devices that are not terminals), that device counts as failed.

### 3.1 Requests and release

- **Requests.** `request` queues a waiter served in order. Its token is
  passed to `deliver` exactly once. That happens on the caller's thread if
  the implicit token is free or acquisition is free, on the helper thread
  after a read, or on the thread dropping another token, which hands the
  token straight to the oldest waiter (after a failure, only the implicit
  one). `deliver` must not block. Dropping the `Request` before delivery
  abandons it, and a byte read for it later is written straight back. A token
  delivered into a channel nobody reads any more is released when the
  channel drops it. `acquire` is a request served over a private channel.
- **`try_acquire`** takes the implicit token, a free token when acquisition
  is free, or a byte that is there at this moment. Otherwise it returns
  `None` and never blocks.
- **Waiting.** The helper waits in `poll`, for the path and for a pipe of its
  own, and reads only when a byte is there. Another client may have been
  faster; the read does not block, and the helper waits again after 1 ms (on
  a terminal `poll` can go on reporting a byte that a client in a blocking
  read is about to take). Ending the
  helper closes the other end of the pipe. A wait never ends in a read that
  nobody can interrupt, and nothing is read once the end was asked for.
- **The end of a pool.** When the last `Pool` clone and `Request` are
  dropped, the helper is ended, and the drop waits until the helper holds no
  byte: neither one it has just read nor a token it is handing to a receiver
  that may be gone. A token already in a channel is not waited for; it is
  released with the channel. The wait has a bound of 10 s. After it, one
  warning names the jobserver and says that a slot the helper holds is lost,
  and the drop returns. Only a machine that does not run the thread, or a
  `deliver` that blocks, can reach the bound.
- **A byte that cannot be written back** while the server is there is
  counted, and their number is one warning at the end of the pool. A write
  into a full pool waits at most 2 s for room. The exit status does not
  change.
- **Warnings** are printed once per process for one jobserver, with the first
  reason. Every message on these paths ignores write errors.
- **`release_all`** (per pool, or for every pool of the process) writes back
  every byte held by live tokens, including tokens delivered but not
  received, ends the helper as above, and marks the pool released: later
  drops return nothing, nothing is read any more, and only the implicit token
  can still be had.
- The helper thread ends with the pool, after `release_all`, or when the
  jobserver fails.

### 3.2 Interface

`slip_exec::jobserver`:

```rust
pub const DEFAULT_FIFO: &str = "/run/slip/jobserver.fifo";
pub const DEFAULT_POOL_SIZE: usize = 8;
pub const STRICT_VAR: &str = "SLIP_JOBSERVER_STRICT";
pub struct Unusable { pub word: String, pub reason: String }      // Display: the warning's first half
pub fn announced(flags: &str) -> Result<Option<PathBuf>, Unusable>;   // "Forms"; opens nothing
pub fn warn_unusable(e: &Unusable);               // for a caller that only passes the jobserver on
pub fn check_strict() -> Result<(), String>;      // "Strict"
pub fn fifo_from_makeflags(flags: &str) -> Option<PathBuf>;
pub fn default_fifo() -> PathBuf;                 // MAKEFLAGS fifo:, else $SLIP_JOBSERVER_FIFO, else DEFAULT_FIFO
pub fn resolve_fifo(makeflags: Option<&str>, fifo_var: Option<PathBuf>) -> PathBuf;
pub fn default_pool_size() -> Result<usize, String>;   // $SLIP_JOBS, else 8
pub fn resolve_pool_size(jobs_var: Option<&str>) -> Result<usize, String>;
pub fn available_cores() -> usize;

#[derive(Clone)] pub struct Pool;                 // clones share the connection
impl Pool {
    pub fn none() -> Pool;
    pub fn from_env() -> Pool;                    // MAKEFLAGS
    pub fn from_makeflags(flags: &str) -> Pool;
    pub fn from_fifo(path: &Path) -> io::Result<Pool>;
    pub fn with_jobs(self, jobs: usize) -> Pool;  // -j, at least 1; default available_cores()
    pub fn jobs(&self) -> usize;
    pub fn describe(&self) -> Option<String>;     // "fifo:<path>", or that it is unusable
    pub fn is_free(&self) -> bool;                // no jobserver announced
    pub fn acquire(&self) -> Token;               // blocking
    pub fn try_acquire(&self) -> Option<Token>;   // never blocks
    pub fn request(&self, deliver: impl FnOnce(Token) + Send + 'static) -> Request;
    pub fn release_all(&self) -> usize;
}
pub struct Token;   pub fn kind(&self) -> Kind;   // released on Drop
pub enum Kind { Free, Implicit, Pool(u8) }
pub struct Request; pub fn is_pending(&self) -> bool;   // Drop abandons
pub fn release_all() -> usize;                    // every pool of the process
pub struct RefillReport { pub idle: usize, pub added: usize }
pub fn status(fifo: &Path) -> io::Result<usize>;
pub fn refill(fifo: &Path, jobs: usize) -> io::Result<RefillReport>;
```

## 4. Child processes

`slip_exec::process` starts and supervises children without unsafe code:

- **Own process group.** Every child is the leader of a new process group, so
  the whole tree under it can be signalled together.
- **Address-space cap.** A child given a cap is started through
  `sh -c 'ulimit -v <KiB> || exit 125; ulimit -c 0 2>/dev/null; exec "$@"' slip-mem-limit <program> <args…>`,
  which applies `RLIMIT_AS` and disables core dumps before `exec`. If the
  cap cannot be applied the wrapper exits with status 125 rather than run
  the program uncapped. If `sh` is not available the child is started
  directly and a warning is printed once.
- **Sampling.** While a child runs, its resident size is read from
  `/proc/<pid>/status` (`VmRSS`, `VmHWM`) at an interval (default 50 ms). The
  process sampled is the child itself (after the wrapper's `exec` that is the
  program); its descendants are not sampled, and workers start none. A
  compiler driver does (`spec/landed/migrate/WP-713.md`): there the sum over
  the child's process group counts, listed at most once per interval. On a
  system without `/proc` every measurement is 0 ("unknown") and
  resident-size caps are not enforced.
- **Killing.** `SIGKILL` to the process group. A child killed for exceeding a
  cap or a time limit is distinguished from one that died by itself: the
  supervisor records why it sent the signal before sending it.
- **Table.** Every live child is in a process-wide table from spawn to reap,
  which is what signal handling (§7) walks.

### 4.1 Child rules

- **Wrapper.** A child with `address_space = Some(b)` runs under the
  wrapper of §4 with `<KiB>` = `b / 1024`, rounded down and at least 1.
  If `ulimit -v` fails, the wrapper exits 125 (`ULIMIT_FAILED`) instead of
  running uncapped. `Some(0)` is refused with `InvalidInput`. `sh` counts
  as "not available" when it is not on the command's own `PATH` (if it
  sets one) or the process's `PATH`. The child then starts directly with
  its streams, and one warning is printed per process.
- **Kill.** `kill` records the reason, unless one is already recorded (the
  first one wins). It then sends `SIGKILL` to the group (`kill -KILL --
  -<pid>`, else the shell builtin) and to the pid. All of this happens under
  the child's lock and only while it is unreaped, so a reused pid is never
  signalled. A child that ended by itself, even by a signal, has no reason.
- **Supervision.** `check` samples first, then kills if `rss > rss_cap`
  (`Memory`) or if the time since spawn is at least `timeout` (`Time`). A
  sample of 0 never exceeds a cap. `wait_supervised` repeats this every
  `interval` until the child exits.
- **Table.** A child is in the table from spawn to reap. A shutdown records
  `Signal`, kills every group and reaps the children itself, so it does not
  depend on their owners polling. A spawn in flight is counted and killed as
  it registers, and every later spawn fails with `Interrupted`. `wait` polls
  `try_wait` (1 ms rising to 25 ms) instead of blocking in `waitpid`, so a
  shutdown is never locked out of a child. Dropping an unreaped `Child`
  kills its group and reaps it.

### 4.2 Interface

`slip_exec::process`:

```rust
pub const SAMPLE_INTERVAL: Duration;              // 50 ms
pub const ULIMIT_FAILED: i32 = 125;
pub const WRAPPER_NAME: &str = "slip-mem-limit";
pub struct Limits { pub address_space: Option<u64>, pub timeout: Option<Duration>, pub rss_cap: Option<u64> }
pub enum Killed { Memory, Time, Signal }
pub struct Sample { pub rss: u64, pub hwm: u64 }  // bytes; from_proc_status(&str), max
pub trait Sampler: Send + Sync { fn sample(&self, pid: u32) -> Sample; }
pub struct ProcSampler;
pub struct Io { pub stdin: Stdio, pub stdout: Stdio, pub stderr: Stdio }   // null(), piped()
pub struct Exit { pub status: ExitStatus, pub killed: Option<Killed>, pub peak: Sample, pub elapsed: Duration }
pub struct Child;
impl Child {
    pub fn spawn(cmd: &Command, io: Io, limits: &Limits) -> io::Result<Child>;
    pub fn id(&self) -> u32;                      // = its process group id
    pub fn limits(&self) -> &Limits;
    pub fn take_stdin/take_stdout/take_stderr(&mut self);
    pub fn elapsed(&self) -> Duration;
    pub fn kill(&self, reason: Killed);
    pub fn killed(&self) -> Option<Killed>;
    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>>;
    pub fn wait(&mut self) -> io::Result<ExitStatus>;
    pub fn sample(&mut self, sampler: &dyn Sampler) -> Sample;
    pub fn peak(&self) -> Sample;
    pub fn check(&mut self, sampler: &dyn Sampler) -> Option<Killed>;
    pub fn wait_supervised(&mut self, sampler: &dyn Sampler, interval: Duration) -> io::Result<Exit>;
}
pub fn live_children() -> Vec<u32>;
pub fn shutting_down() -> bool;
pub fn kill_live_children(grace: Duration) -> usize;
pub fn kill_live_children_now();
```

## 5. Workers

### 5.1 Roles

The **coordinator** is the `slip` process the user started. A **worker** is a
child process started as `<worker command>` (for `slip`: the same executable
with the hidden subcommand `__worker`). `slip_exec` is given the worker
command and, on the worker side, a `Task`:

```rust
pub trait Task {
    /// Do one observer's work and return the shard to publish.
    /// An `Err` is an internal failure of the worker, not a diagnostic about
    /// the subject: diagnostics are a shard with status `diagnosed`.
    fn run(&mut self, job: &Job) -> Result<Shard, String>;
}
```

`Job` carries the plan's `Observer` record, the phase and the round, and
what else the job of that phase needs (§5.2). `Shard`
is the model type of `spec/model.md` §8. `slip_exec::worker::serve(task)` is
the worker's main loop.

### 5.2 Protocol

Coordinator and worker talk over the worker's standard input and output.
Each message is a `u32le` length followed by that many bytes, which are one
record in the encoding of `spec/model.md` §2. The worker's standard error is
captured to the attempt's log file.

| Direction | Message | Fields |
|---|---|---|
| to worker | `Job = 1` | `store: bytes` (path), `plan: digest`, `phase`, `round: uv`, `observer: Observer`, `transform: opt<digest>`, `post: opt<Post>`, `files: opt<digest>`, `base_image: opt<digest>` |
| to worker | `Exit = 2` | — |
| to worker | `Image = 3` | `dev: uv`, `ino: uv`, `digest: digest` |
| to coordinator | `Ready = 1` | `protocol: uv` (6), `tool: str` |
| to coordinator | `Done = 2` | `observer: digest`, `shard: digest` (content id), `cpu_ns: uv`, `peak_rss: uv` |
| to coordinator | `Failed = 3` | `observer: digest`, `message: str` |
| to coordinator | `Done = 4` | same fields as tag 2, followed by `frontend_runs: uv`, `pre_cached: bool`, `snapshot_bytes: uv` |

Each message starts with its tag as a `uv`.

```
Post      := pre:      uv              the round of the map shards the job compares against (spec/verify.md §5.2 step 0)
             declared: digest          content id of a DECL container in the job's store (§2)
             image:    PostImage       spec/verify.md §5.1
PostImage := tree = 0:    list<RootMap>     strictly ascending by `subject`; empty: the identity
           | overlay = 1: digest            content id of an OVLY container in the job's store (spec/edits.md §7.1)
RootMap   := subject: path, post: path
```

**Protocol 6.** WP-464 (M4) added `base_image: opt<digest>` after `files` on `Job` (`spec/edits.md` §8.7.3). When present (Map phase only; refused on Verify),
`base_image` names an `IMAG` container in the job's store (`images/<id>.imag`)
whose single overlay the map worker parses over `T(0)` without chaining
`IMAG.base`.

**Protocol 5.** A verify task calls `set_verify_work` on its job thread
to report its front-end runs, pre-image cache hit and pre-image snapshot
bytes written including trailers (`spec/model.md` §9). The worker sends
these on a successful completion using tag 4. The task's
thread ends after one job, so its measurements cannot pass to another
job even when the worker is reused. A map job or a task that supplies
no measurements uses tag 2. Both tags denote `Done` throughout this spec.
A failed task sends only `Failed`.

**Protocol 4.** WP-482 added `Image = 3`
(an optional coordinator executable identity hint sent at most once before the
first `Job`; on Linux the coordinator pins its open `/proc/self/exe` and sends
`(dev, ino, digest)`, and the worker accepts `digest` only if `fstat` on its
own `/proc/self/exe` matches `(dev, ino)`, otherwise hashing locally). Protocol
3 (WP-172) added `files` after `post` on `Job`; protocol 2 (M2) had `transform`
and `post` only, and protocol 1 (M0, M1 before the verify command) had none of
the three.

The four optional fields carry what a job needs beyond its observer:

- `transform`, for a map job that runs a transform after the parse and
  the digest (`spec/edits.md` §8.1): the content id of a `TRFM` container
  in the job's store. Absent, the job is the map job of `spec/model.md`
  §8.5.
- `post`, for every verify job: the round's parameters. One pool of
  workers can then serve any round, a worker started for one run is not
  tied to it, and a verify shard records what it was made with
  (`spec/verify.md` §9, `binding`).
- `files`, for a map job that writes owned lists (`spec/model.md` §8.10,
  WP-172): the content id of a blob in the job's store holding an encoded
  `Ownership` record (`spec/edits.md` §2.1: `owned`, then `readonly`).

A map job with a `post`, a map job with both `files` and a `transform`, a
verify job with a `transform`, a verify job with `files`, and a verify job
without a `post` are refused by the task: the worker answers `Failed`,
naming which (§8.4). A coordinator refuses a worker whose `Ready` names
another protocol than its own (a protocol violation, §5.6). Nothing is
negotiated: coordinator and worker are one executable.

The worker sends `Ready` once at start. For each `Job` it runs the task on a
thread with a large stack (`--worker-stack`, default 1 GiB reserved), catches
a panic of that thread, publishes the shard to the store (§2) and answers
`Done`, or answers `Failed`. Before `Done` it reads its own CPU time and peak
resident size from `/proc/self` (0 if unavailable). On `Exit` or end of
input it exits with status 0. The coordinator does not send `Exit`: closing
the worker's standard input is its `Exit` (§5.6).

A worker runs at most `--worker-jobs` jobs (default 1; 16 for `slip map
--transform`, where each worker compiles the transform once, for its first
job: provisional until WP-093 has measured compile time per worker and
memory growth across jobs; an explicit `--worker-jobs` wins in both cases)
and is then replaced by a new process. With the default every observer gets a fresh process, so
`peak_rss` is that observer's alone. With a larger value the worker resets
its peak counter between jobs where the system allows it
(`/proc/self/clear_refs`); where it does not, `peak_rss` is reported as 0.
Since WP-148 (Kiln WP-2121), `slip_kiln` passes each observer's
`Command.directory` per run (`FrontEndOptions::working_directory`) and
never changes the process's current directory: a worker serving
`--worker-jobs > 1` (or an in-process command such as `slip units` or
`slip declare`) can therefore parse observers from different directories
sequentially or concurrently without cross-directory interference. What
still keeps `--worker-jobs 1` as the default (and limits reuse or
in-worker concurrency) is:

- the worker protocol (§5.2) is synchronous, one job in flight per worker
  process;
- `peak_rss` attribution depends on `/proc/self/clear_refs`, and allocator
  retention from earlier observers remains in the worker's RSS (counting
  against its memory cap and admission estimates);
- standard error log splitting between consecutive jobs follows
  coordinator assignment rather than worker timing (§5.6 "Logs"), and
  concurrent jobs in one process would interleave standard error;
- `slip_spelling`'s process-wide directory spelling cache (`spec/edits.md`
  §2.1 "The tree does not change during a run") persists across jobs in a
  reused worker;
- for a script transform, `Loaded::run` is pinned to the compiling thread
  and exclusive (`&mut self`), and a retired transform ends the worker
  (`spec/api.md` §2.5 rule 5, §2.8);
- a crash or memory-cap kill of a reused worker stops the worker rather
  than isolating one observer per fresh process.

Anything else is a **protocol violation** and is treated as a crash: a
message that does not decode, a `Done` for another observer, a `Done` whose
shard is not in the store or does not open as a `SHRD` for that observer and
phase, output from a worker that holds no job. §5.6 "Messages" lists every
violation.

### 5.3 Scheduling

Pending jobs are in plan order (largest first). A job is started when all of
these hold: the number running is below `-j`; a token is held (§3); and
admission accepts it (§6).

### 5.4 What every observer ends with

| What happened | `End` (run record) | Shard |
|---|---|---|
| The worker answered `Done` | `completed` | the worker's |
| The worker answered `Failed`, exited, was killed by a signal, or violated the protocol | `crashed` | after the retry (below), a shard with status `failed` written by the coordinator; `message` is the worker's message, or one line saying why followed by the end of its log (§5.6 "The coordinator's shard") |
| Killed for exceeding its memory cap | `killed_memory` | as above, after the retries of §6 |
| Killed for exceeding `--observer-timeout` (default 3600 s; 0 disables) | `killed_time` | `failed`, no retry |
| The run was interrupted | `cancelled` | none |

A crashed job is retried once. Every attempt is a `Job` entry in the run
record, with its attempt number.

### 5.5 The worker's side

- **Messages.** The tag is checked first: an unknown tag (0 included) is
  `Malformed` at offset 0. The observer is checked by `decode_observer`
  (`spec/model.md` §5.5), the phase by `decode_phase`. A `PostImage` tag
  other than 0 and 1 is `Malformed` at the tag; root maps that are not
  strictly ascending by `subject` are `Malformed` at the first byte of
  the first root map out of order (`spec/model.md` §2: a sorted list in
  another order). A byte after the last field is `Malformed` at that byte
  (`Decoder::finish`).
- **Frames.** `read_frame` returns `None` only if the input ends before
  the first byte of a length; an end inside the length or the payload is
  `UnexpectedEof`; a length above `max` is `InvalidData`, refused after
  reading the four length bytes and before allocating; the payload buffer
  grows as bytes arrive. `write_frame` refuses a payload of 4 GiB or more
  (`InvalidInput`). Either side accepts frames of at most `FRAME_MAX`
  (64 MiB).
- **`serve`.** Sends `Ready { protocol: PROTOCOL, tool }`. Then, until `max_jobs`
  jobs have been answered: reads a frame (end of input: returns `Ok`);
  `Exit` returns `Ok`; `Image` is accepted at most once before the first `Job`
  (delivered to `Task::coordinator_image`; a second `Image` or one after any
  job returns `InvalidData`); a frame that does not decode, or is over
  `FRAME_MAX`, returns an `InvalidData` error (the worker's `main` then
  exits non-zero, which the coordinator sees as a crash). `max_jobs = 0`
  sends `Ready` and returns without reading.
- **A job** runs on a scoped thread named `slip-job` with `stack_bytes` of
  stack (if the thread cannot be started, `Failed`). Its shard must pass
  `Shard::validate` and name the job's observer, phase and round, or the
  answer is `Failed` with a message saying so. The store named by the job
  is opened `Shared` and the shard published; a failure there is `Failed`.
  Otherwise `Done` with the shard's content id.
- **A panic** of the job thread is `Failed` with the message
  `panicked: <panic message>` (`a panic with a non-text payload` if it has
  none), after which `serve` returns `Ok` even if jobs remain: the task's
  state is suspect, so the next observer gets a fresh process. The panic
  hook's report goes to standard error, that is, the attempt's log.
- **`Failed.message`** is clipped to 4096 bytes at a character boundary
  (`clip_message`) by `serve`, since it only ever becomes a shard message.
- **`cpu_ns`** is user plus system time of the whole process from
  `/proc/self/stat` (fields 14 and 15, in units of `USER_HZ` = 100), as the
  difference since the end of the previous job, or since process start for
  the first job (including worker startup and any image identity check), so
  the jobs of one worker add up to its total CPU time. 0 if unavailable.
- **`peak_rss`** is `VmHWM` of `/proc/self/status`, read before `Done`.
  Before every job but the first, `serve` writes `5` to
  `/proc/self/clear_refs`; if that fails, that job's `peak_rss` is 0.

### 5.6 The coordinator

`slip_exec::pool::run` runs one phase over a list of observers.

- **The loop waits** in `recv_timeout` on one channel until the next
  sampling instant. Into that channel go: each worker's messages (a thread
  per worker reads its standard output, one frame at a time, at most
  `FRAME_MAX`, and reports end of output), the end of its standard
  error (a second thread copies it to the current attempt's log), tokens
  (`jobserver::Pool::request` delivers into it), and the cancellation
  (`pool::cleanup_on_signal`, §7.1). A third thread per worker writes its
  standard input, so a worker that does not read cannot block the loop.
  Exited children are reaped with `try_wait` at each wakeup; at each
  sampling instant (`sample_interval`, at least 1 ms) the running workers
  are sampled and the time limit checked. While a worker is ending (its
  output ended, it is reaped but its streams are open, its input is
  closed, or it is being killed) the wait is at most 5 ms. Nothing blocks
  the loop otherwise.
- **Tokens and `-j`.** At most `min(options.jobs, tokens.jobs())` (each at
  least 1) jobs run. A token is requested only when fewer run and
  `Admission::peek` would start a job; at most one request is outstanding.
  A token that arrives when no job can start is dropped (returned). Each
  job holds its token until its attempt is finished (for a killed job:
  until the process is reaped), then drops it. When a job starts, the next
  token is requested at once, so jobs whose tokens are available now start
  before the next sampling instant. `workers_max` counts running jobs.
- **Workers.** Started as `program args…`, `env_remove` applied, all three
  streams piped, under `Admission::address_space_cap` (none with `B = 0`),
  with no `Limits::rss_cap` or `timeout`: caps and the time limit are the
  coordinator's (the time limit runs from the job's start, not the
  process's). The `Job` is sent at once (not after `Ready`). A worker gets
  at most `worker_jobs` jobs; after the last its input is closed (that is
  its `Exit`; the `Exit` message is never sent). An idle worker is reused
  while jobs are pending; once none is pending its input is closed. A
  worker whose input is closed and that has no job is killed if it has not
  exited 5 s later; one whose output ended and that has not exited 1 s
  later is killed. `worker_jobs` must not exceed the worker's own limit in
  `args`, or an idle worker may have exited when it is given a job (that
  job then crashes and is retried).
- **Messages.** The first message must be `Ready` with protocol 6 (its
  `tool` is not checked). Violations, each a crash of the job the worker
  holds (if any) with the message `protocol violation: <what>`: a frame
  that does not decode or cannot be read, a second `Ready`, any other
  message first, `Done` or `Failed` with no job or for another observer,
  a tag 4 `Done` for a map job, a `Done` whose shard is absent from
  `shards/<plan>/<phase>.<round>/<observer>.shard`, unreadable, not valid,
  of another content id, or for another observer, phase or round. The
  worker is killed and never reused; later messages are ignored. Output
  from a worker that holds no job is a violation with no job to fail. A
  job being killed (cap, pressure, time) ignores the worker's later `Done`
  or `Failed`: the decision stands.
- **A worker that answered `Failed`** is not reused (its input is closed).
- **End of an attempt** (§5.4). `Done` and `Failed` finish the attempt when
  they arrive. Otherwise the attempt is finished once its process is reaped
  and both its streams ended, or 1 s after the reap. An attempt whose
  worker ends without answering is a crash: `the worker ended without
  answering (<exit status>)`. A worker that cannot be started is a crash
  of the job: `cannot start the worker <program>: <error>`.
- **Attempts and retries.** A crash (including `Failed`) is retried once,
  at the head of the queue, as attempt + 1. A cap kill with `retry` is
  attempt + 1. A pressure kill keeps the attempt number (it is not an
  attempt): the run record has two entries with that number, the first
  `killed_memory` with no shard. The crash retry and the cap retry are
  independent: a job can have both.
- **The coordinator's shard** (`failed`, no `inputs`, no counters) carries,
  for `Failed`, the worker's message (`the worker failed without a message`
  if empty); otherwise one line saying why (`protocol violation: …`, `the
  worker ended without answering (…)`, `killed: resident size N bytes
  exceeded the cap of M bytes`, `killed: exceeded the observer timeout of
  Ns`), then a newline and as much of the end of the attempt's log as fits
  in 4096 bytes (cut at a character boundary, lossily decoded, trailing
  white space removed). The final attempt's run-record entry carries its
  content id; earlier ones carry none.
- **Logs.** A log is created (truncated) when the attempt starts and
  receives the worker's standard error while it holds that job; bytes the
  worker writes while idle go nowhere. With `worker_jobs > 1` the split
  between consecutive jobs follows the coordinator's assignment, not the
  worker's timing. The log is removed for `completed`, pressure-killed and
  `cancelled` attempts, and kept for every other end.
- **Workers' `tmp/` entries** (§2 "Cleaning"). The coordinator removes a
  worker's entries (`Store::remove_entries_of`) at the moment
  `Child::try_wait` first returns the worker's status (whatever ended it),
  before anything else is started, so the pid cannot have been given to a
  new worker of this run; and, when the run is abandoned (cancellation or
  an error, below), for every worker still known, reaped or not: each has
  been sent `SIGKILL` and runs no more user code. Each worker's entries are
  removed once. Failures are ignored: the next exclusive open removes what
  is left (§2). The worker's process group is not searched for descendants
  (a worker runs the front end in its own process).
- **Samples.** A worker is sampled from its `Ready` on. Before its `exec` a
  new process shares the memory of the coordinator, and `/proc/<pid>/status`
  gives the coordinator's size for it, which can be many times a worker's. The
  coordinator can sample that early: the system lets it go on just before the
  new process has its own memory. `Ready` comes from the worker's own program.
  Until then the job counts with its estimate only (§6): no size of it is in
  the pressure sum, compared with the cap, or recorded. The time limit counts
  from the start of the attempt all the same.
- **Run record.** Jobs in the order their attempts finished; `queued_ns`
  is from the start of `run` to the attempt's start; `wall_ns` to its
  finish; `cpu_ns` is the worker's (0 unless `Done`); `peak_rss` is the
  larger of the largest sampled `VmRSS` (and the sampled `VmHWM` for a
  process's first job) and `Done.peak_rss`; `estimate` is the `e` the job
  was admitted with (§6); `cores` is `jobserver::available_cores()`;
  `peak_rss_sum` the largest sum of one sampling round; `memory_budget` is
  `B`. A checked tag 4 completion contributes its measurements to the
  corresponding entry in `verify` (`spec/model.md` §9). All other attempts
  have no measurement, including attempts with a coordinator-written shard.
- **Summary.** `Summary::statuses` counts the final shards by status,
  `ends` the run-record entries by end. `Summary::outcomes` has one element
  per observer given to `run`, in that order (plan order), for the final
  shard: its observer id, its `outcome.status`, and the first line of its
  `outcome.message` as `str::lines` gives it (empty for an empty message).
  For a shard the worker wrote, it comes from the shard the coordinator
  already reads to check a `Done`; for one the coordinator writes, from
  the message it writes (clipped as written). `statuses` counts the same
  statuses.
- **Errors.** A store error reading an earlier run record is returned
  before anything starts. A store or I/O error later (a log or shard that
  cannot be written, a child that cannot be waited for) ends the run: the
  workers are killed and reaped (at most 10 s), every job not finished is
  recorded `cancelled`, the run record is published (errors ignored) and
  the error returned.

### 5.7 Interface

`slip_exec::worker`:

```rust
pub const PROTOCOL: u64 = 6;
pub const FRAME_MAX: usize = 64 << 20;
pub struct Job { pub store: Vec<u8>, pub plan: Digest, pub phase: Phase, pub round: u64, pub observer: Observer,
                 pub transform: Option<Digest>, pub post: Option<Post>, pub files: Option<Digest>, pub base_image: Option<Digest> }
pub struct Post { pub pre: u64, pub declared: Digest, pub image: PostImage }
pub enum PostImage { Tree(Vec<(Vec<u8>, Vec<u8>)>), Overlay(Digest) }   // (subject, post), ascending
impl Job { pub fn store_path(&self) -> &Path; }
pub struct ImageIdentity { pub dev: u64, pub ino: u64, pub digest: Digest }
pub trait Task {
    fn coordinator_image(&mut self, _image: ImageIdentity) {}
    fn run(&mut self, job: &Job) -> Result<Shard, String>;
}   // §5.1
pub enum ToWorker { Job(Box<Job>), Exit, Image(ImageIdentity) }
pub fn set_verify_work(work: VerifyWork);
pub enum ToCoordinator { Ready { protocol: u64, tool: String },
                         Done { observer: Digest, shard: Digest, cpu_ns: u64, peak_rss: u64, verify: Option<VerifyWork> },
                         Failed { observer: Digest, message: String } }
// encode(&self) -> Vec<u8>; decode(&[u8]) -> Result<Self, wire::Error>, for both
pub fn write_frame(w: &mut impl Write, payload: &[u8]) -> io::Result<()>;
pub fn read_frame(r: &mut impl Read, max: usize) -> io::Result<Option<Vec<u8>>>;
pub struct ServeOptions { pub tool: String, pub stack_bytes: usize, pub max_jobs: u64 }
pub fn serve(task: impl Task + Send, options: &ServeOptions, input: impl Read, output: impl Write) -> io::Result<()>;
pub fn cpu_ns_from_stat(text: &str) -> Option<u64>;
```

`slip_exec::pool` (the coordinator, §5.3–§7):

```rust
pub const DEFAULT_OBSERVER_TIMEOUT: Duration;                     // 1 h
pub struct WorkerCommand { pub program: PathBuf, pub args: Vec<OsString>, pub env_remove: Vec<OsString> }
pub struct Options { pub jobs: usize, pub admission: admission::Config, pub observer_timeout: Option<Duration>,
                     pub worker_jobs: u64, pub sample_interval: Duration, pub tool_slip: String, pub tool_kiln: String,
                     pub image_identity: Option<ImageIdentity> }
impl Options { pub fn new(jobs: usize, admission: admission::Config) -> Options; }   // the others at their defaults
pub struct Summary { pub run: RunRecord, pub run_path: PathBuf, pub statuses: [u64; 4], pub ends: [u64; 5],
                     pub outcomes: Vec<ObserverOutcome> }
pub struct ObserverOutcome { pub observer: Digest, pub status: Status, pub message: String }
pub enum PoolError { Store(StoreError), Io(io::Error), Refused(&'static str), Cancelled }   // Display, Error, From<StoreError>, From<io::Error>
pub fn run(store: &Store, plan_id: &Digest, observers: &[Observer], phase: Phase, round: u64,
           worker: &WorkerCommand, options: &Options, tokens: &jobserver::Pool, sampler: &dyn process::Sampler)
           -> Result<Summary, PoolError>;
/// `run` with the optional fields of protocol 3, the same for every job of the run. `run` is this with none.
pub struct JobExtra { pub transform: Option<Digest>, pub post: Option<Post>, pub files: Option<Digest>, pub base_image: Option<Digest> }
pub fn run_with(store: &Store, plan_id: &Digest, observers: &[Observer], phase: Phase, round: u64, extra: &JobExtra,
                worker: &WorkerCommand, options: &Options, tokens: &jobserver::Pool, sampler: &dyn process::Sampler)
                -> Result<Summary, PoolError>;
/// The records of §6.1 "Estimate": the newest 8 of `phase`, those that decode, the newest first.
pub fn peak_records(store: &Store, plan: &Digest, phase: Phase)
                    -> Result<impl Iterator<Item = Result<RunRecord, StoreError>>, StoreError>;
pub fn cleanup_on_signal(store: &Store) -> impl FnOnce() + Send + 'static;   // §7.1
```

`run_with` refuses, before anything is read or started, the five
combinations the task refuses (§5.2: a map phase with a `post`, a map
phase with both `files` and a `transform`, a verify phase with a
`transform`, a verify phase with `files`, a verify phase without a `post`):
`PoolError::Refused`, whose `Display` is the text naming the combination.
It is a mistake of the caller, not bad input: a command maps it to the
internal-error status (§8.5, 70), not to the `Input` status of `Store`
and `Io`. `run` is `run_with` with neither field, so `run` with phase
`verify` is refused.

## 6. Memory admission

**Budget.** `B` is `--memory <size>` if given. Otherwise it is the smaller of
the cgroup memory limit of the process (cgroup v2 `memory.max`, when it is a
number) and the machine's total memory, minus a reserve of the larger of
2 GiB and one tenth. `--memory 0` disables admission and caps.

**Estimate.** Each job has an estimate `e`, in bytes:

1. its newest recorded peak in this phase of the plan, times 1.25; else
2. in a `verify`, its newest recorded peak in the plan's map phase, times
   `F` = 3.25 (a map takes map records only, because `F` holds for no other
   direction); else
3. `--estimate-base` (default 512 MiB) plus `--estimate-per-byte` (default
   64) times the main file's size.

The newest recorded peak of an observer is the one in the most recent run
record that has a peak for it. That need not be the most recent record of the
phase: a migrate run maps a few of its units again, also just before a `verify`.

Rule 2 is for the first `verify` of a run: the maps before it have measured
every unit, and the file's size says little about what a unit includes.
`F` was measured on LLVM's Support library (WP-1121, 2027-01-01: 157 units, a
run with `--judged-control --outcome-digest only`): the first `verify` of a unit
needs 2.58 times its peak in the map before it at the median, 3.02 times at the
99th percentile, 3.08 times at most. With 3.25, each of the 157 units gets an
estimate that is at least its peak. (WP-1030 measured 3.0 and 3.3 there, and
took 3.5.) An estimate that is too high costs a worker's start for some time;
one that is too low costs the work of a worker that is killed.

A `verify` also learns while it runs. Once 32 of its jobs that rule 2 estimated
have completed with a known peak, each job that rule 2 estimated and that has
not started yet gets another estimate: its peak in the map times `q`, times
1.25. `q` is the largest ratio of a completed job's peak to its peak in the map.
It is at least 1, and at most `F` without its quarter, so that no estimate is
above that of rule 2. The first `q` can only lower an estimate; after that `q`
grows with a later job that needed more, and never falls. A job that started
keeps its estimate, also when it goes back to the queue.

**Reservation.** A running job reserves `r = max(e, its sampled resident
size)`. `R` is the sum of the reservations of running jobs.

**Admission.** A pending job is admitted if `R + e ≤ B`, or if nothing is
running. The scheduler takes the first pending job in plan order that is
admitted (so a smaller job may start while a larger one waits). A job that
has been passed over 64 times blocks all later jobs until it is admitted.

**Caps.** A job's resident-size cap is `--observer-memory` (default `B`); a
job whose sampled resident size exceeds it is killed (`killed_memory`). Its
address-space cap (§4) is twice the resident-size cap plus the worker stack
plus 1 GiB.

**Pressure.** If the sampled resident sizes of all running jobs sum to more
than `B` while more than one job is running, the job that started most
recently is killed and put back at the head of the queue with
`e = 2 ×` its last sampled size. This is not an attempt and not a failure;
it is recorded in the run record with `End = killed_memory` and no shard. A
job requeued this way three times runs alone from then on.

**Retry.** A job killed at its cap while other jobs were running is retried
once, alone (nothing else is admitted while it runs). Killed at its cap
alone, it fails.

All sampling is at the interval of §4. Decisions use sampled values only, so
a test can drive the scheduler with a fake sampler.

### 6.1 Admission rules

`slip_exec::admission` is pure: no clock, no processes, no I/O. It owns the
queue of pending jobs, so a requeue at the head is its own act.

- **Budget.** `budget_from_system` takes `m`, the smaller of the cgroup
  limit and the total (either alone when the other is unknown: `None`, or
  a total of 0) and returns `m − max(2 GiB, m / 10)`. When that reserve is
  not smaller than `m` (a machine of 2 GiB or less) the reserve is `m / 10`
  only. Unknown memory (`None`, 0) gives 0, which disables admission.
  `read_system` takes the smallest `memory.max` number along the process's
  cgroup v2 directory (`/proc/self/cgroup` `0::` line, under
  `/sys/fs/cgroup`) and its ancestors, and `MemTotal` of `/proc/meminfo`.
- **Estimate.** The records of a phase, any round, are read from the newest
  back (`Store::runs_newest_first`) until every observer of the pool has a
  peak, and at most 8 of them. An observer's peak is the largest `peak_rss` of
  its jobs in the first record where that is not 0; 0 counts as unknown.
  Rule 2 reads the map's records in the same way, and only for the observers
  that rule 1 left. Each observer falls alone: one that a record lacks does not
  change the rule of the others. An observer whose newest peak is older than
  the 8 records falls to the next rule. The pool chooses the peak
  (`slip_exec::pool`); `estimate` gets one map, in which a map's peak is
  already multiplied by 13/5 for a `verify`, and adds the quarter to either:
  `× 1.25` is `p + p / 4`. A record that does not decode has no peak, and
  counts as one of the 8. All arithmetic saturates.
- **Learning.** The pool computes `q` (`slip_exec::pool`, `verify_ratio`), as a
  fraction of two peaks. A job counts when it ends as `completed`, with the peak of
  its run record; one that crashed or was killed does not. Before the 32nd, nothing
  changes. At the 32nd, and at each later one that raises `q`, the pool calls
  `estimate_again`, which replaces the estimates of the pending jobs that were never
  picked; a job that rule 1 or 3 estimated has no peak there and keeps its own. A
  requeued job keeps its estimate, `2 ×` its last sample after pressure. What runs
  keeps its reservation. The run's log has a line for the first `q`, and for one
  more than a tenth above the last that it has: `verify estimate: <q> times the map's
  peak after <n> jobs (was <the one before>)`. Both factors are without the quarter,
  and the first one before is that of rule 2.
- **Pick.** With `B = 0`: the head of the queue (no admission, no caps, no
  decisions). Otherwise nothing while a running job runs alone; then the
  queue is scanned in order: a job that must run alone is admitted only
  when nothing runs, and until then it **blocks the jobs after it**; a job
  is admitted if nothing runs or `R + e ≤ B`; a job not admitted that has
  been passed over `SKIP_LIMIT` times blocks the jobs after it. When a job
  is started, every job before it in the queue is passed over once more.
- **Reservation.** A running job's sample is its last one (0 before the
  first); its reservation `max(e, sample)` lasts until `finished`, also
  while it is being killed.
- **Caps** (`on_samples`, `B > 0`): `rss > cap` (strictly; 0 never) is
  `KillAtCap`. `retry` is true when more than one job is running and the
  job has not had its cap retry. The retry is at the head of the queue,
  alone, once; a job retried for its cap and killed at its cap again (it
  then runs alone) fails.
- **Pressure** (after the caps of the same round): the jobs neither being
  killed nor `stopping` are summed; if the sum exceeds `B` and more than
  one of them runs, the one started last (start order, not plan order) is
  `KillForPressure`, at most one per round. Its new `e` is `2 ×` its last
  sample, or its old `e` when that sample is 0. It goes back at the head
  of the queue when it `finished`; from its third such requeue on it runs
  alone, for every later run (a crash retry included).
- **`finished(job, retry)`**: a decision taken by `on_samples` wins over
  `retry` (a job failed at its cap is never requeued); otherwise `retry`
  puts the job at the head of the queue. Unknown or not running: nothing.
- **`stopping(job)`**: the coordinator is ending the job for a reason of
  its own (a time limit, a protocol violation); it keeps its reservation
  until `finished` but is no longer decided on.

### 6.2 Interface

`slip_exec::admission`:

```rust
pub const GIB: u64; pub const DEFAULT_ESTIMATE_BASE: u64 /* 512 MiB */;
pub const DEFAULT_ESTIMATE_PER_BYTE: u64 /* 64 */; pub const DEFAULT_WORKER_STACK: u64 /* 1 GiB */;
pub const SKIP_LIMIT: u32 /* 64 */; pub const ALONE_AFTER_REQUEUES: u32 /* 3 */;
pub struct Config { pub budget: u64, pub estimate_base: u64, pub estimate_per_byte: u64,
                    pub observer_memory: Option<u64>, pub worker_stack: u64 }
impl Config { pub fn with_budget(budget: u64) -> Config; }        // the other fields at their defaults
pub fn budget_from_system(cgroup_max: Option<u64>, total: u64) -> u64;
pub fn read_system() -> (Option<u64>, u64);
pub fn meminfo_total(text: &str) -> Option<u64>;                  // parsers behind read_system
pub fn cgroup_memory_max(text: &str) -> Option<u64>;
pub fn cgroup_v2_path(text: &str) -> Option<&str>;
pub fn estimate<S: BuildHasher>(config: &Config, previous: &HashMap<Digest, u64, S>, observer: &Observer) -> u64;
pub type JobKey = usize;                                          // index into the observers given
pub enum Decision { KillAtCap { job: JobKey, retry: bool }, KillForPressure { job: JobKey, estimate: u64 } }
pub struct Pick { pub job: JobKey, pub estimate: u64, pub alone: bool }
pub struct Admission;
impl Admission {
    pub fn new<S: BuildHasher>(config: Config, previous: &HashMap<Digest, u64, S>, observers: &[Observer]) -> Admission;
    pub fn config(&self) -> &Config;
    pub fn estimate(&self, job: JobKey) -> u64;                   // current e
    pub fn estimate_again(&mut self, expected: impl Fn(JobKey) -> Option<u64>);  // pending jobs never picked: peak × 1.25
    pub fn rss_cap(&self) -> Option<u64>;  pub fn address_space_cap(&self) -> Option<u64>;
    pub fn reserved(&self) -> u64;                                // R
    pub fn pending(&self) -> impl Iterator<Item = JobKey>;  pub fn pending_len(&self) -> usize;
    pub fn running(&self) -> impl Iterator<Item = JobKey>;  pub fn running_len(&self) -> usize;
    pub fn skips(&self, job: JobKey) -> u32;  pub fn requeues(&self, job: JobKey) -> u32;
    pub fn runs_alone(&self, job: JobKey) -> bool;
    pub fn peek(&self) -> Option<JobKey>;                         // what pick would start; no change
    pub fn pick(&mut self) -> Option<Pick>;                       // selects AND marks running
    pub fn on_samples(&mut self, samples: &[(JobKey, u64)]) -> Vec<Decision>;
    pub fn finished(&mut self, job: JobKey, retry: bool);
    pub fn stopping(&mut self, job: JobKey);  pub fn is_killing(&self, job: JobKey) -> bool;
}
```

## 7. Signals

On `SIGINT` or `SIGTERM` the coordinator: kills every live child's process
group (§4); waits for them to be reaped (at most 10 s); returns every pool
token it holds (§3); writes the run record with the remaining jobs as
`cancelled` (best effort); removes its workers' `tmp/` entries (§2
"Cleaning"), its own `tmp/` files and the store lock; prints one line to
standard error; and ends by the signal's default action, so its parent sees
it killed by that signal. A second signal 0.5 s or more after the
first ends the process at once, after killing the children and returning the
tokens. The process ends at the latest 15 s after the first signal. No write
to standard error on these paths may panic or block the exit.

`SIGKILL` cannot be handled: tokens held are lost (those of a fifo are
restored with `cargo xtask jobserver refill`; behind a character device they
are the server's to restore, §3 "Inspection") and the store keeps a stale lock
and `tmp/` entries (its own and its workers'), which the next run clears (§2).

A worker does not handle signals; it dies with its process group.

### 7.1 The signal path

- `signals::install` is idempotent: only the first call installs anything.
  Later calls drop their callback and return `false`. It also installs a
  panic hook: a thread other than the signal threads that panics during an
  interruption waits for the process to end.
- **Cleanup order** (cleanup thread): `kill_live_children(reap)`, then
  `jobserver::release_all()`, then the callback (a panic in it is caught),
  then the single line
  `slip: signal N: killed K child process(es), returned T jobserver token(s)`.
  `; the cleanup callback panicked` is appended if it did. The process then
  ends by the signal's default action, or by `_exit(128 + N)` if that cannot
  be emulated.
- **Bound or second signal.** Both kill every group without waiting and
  return the tokens. Their line is
  `slip: signal N: cleanup still running after <bound>s; exiting anyway`
  (`<bound>` in seconds with one decimal) or
  `slip: signal N: exiting without waiting for cleanup`, written from a
  thread the signal thread waits on for at most 100 ms.
- `finish(code)` returns `code` unless the process is interrupted. If it is,
  `finish` waits like `exit_interrupted`, which ends the process itself 5 s
  after the bound if the signal thread has not.
- **The coordinator.** `pool::run` is cancelled when
  `signals::interrupted()` is set or `pool::cleanup_on_signal`'s callback
  runs. It then does what its error path does (§5.6 "Errors") and returns
  `PoolError::Cancelled`: the running jobs and every pending one (attempt
  number of its next run, `queued_ns` the time of the cancellation,
  `wall_ns` 0) are `cancelled`, with no shard. A worker found dead after
  the interruption is never counted as a crash and no `failed` shard is
  written for it. Tokens are dropped with the coordinator; after
  `jobserver::release_all` that returns nothing.
- **`pool::cleanup_on_signal(store)`** is the callback for
  `signals::install` in a process that runs phases. Each run in progress
  registers the pids of the workers it started whose `tmp/` entries it has
  not removed yet. The callback tells every run in progress that it is
  cancelled, waits at most 3 s for each to publish its run record, removes
  the `tmp/` entries of every pid still registered (the signal path has
  killed every child by then), and then runs `store::cleanup_on_signal`
  (§2.1 "Closing"). A run that finishes its cancellation in time has
  emptied its registry, so the removal here matters only for a run that
  does not. Whichever of the coordinator and the signal path kills and
  reaps the workers first, the other finds nothing left, so the counts in
  the signal line vary; the fifo is whole either way.

### 7.2 Interface

`slip_exec::signals`:

```rust
pub struct Timing { pub reap: Duration, pub bound: Duration, pub duplicate: Duration }  // default 10 s, 15 s, 0.5 s
pub const SIGNAL_THREAD: &str; pub const CLEANUP_THREAD: &str;
pub fn install(on_cleanup: Box<dyn FnOnce() + Send>) -> bool;
pub fn install_with(on_cleanup: Box<dyn FnOnce() + Send>, timing: Timing) -> bool;
pub fn interrupted() -> Option<i32>;
pub fn finish(code: ExitCode) -> ExitCode;
pub fn exit_interrupted() -> !;
```

## 8. Commands

```
slip plan  --db [<name>=]<compile_commands.json>…  [--store <dir>] [-j <n>]
slip parse (--plan <id or file> | --db [<name>=]<compile_commands.json>…)
           [--owned <path>]… [--readonly <path>]…
           [--store <dir>] [-j <n>] [--only <substring>]… [--limit <n>]
           [--memory <size>] [--observer-memory <size>] [--observer-timeout <seconds>]
           [--estimate-base <size>] [--estimate-per-byte <n>]
           [--worker-jobs <n>] [--worker-stack <size>]
slip verify --plan <id or file> [--round <n>] [--declared <file>]
           [--root <dir>]… [--post <dir>]… [--findings <n>] [--locate <n>] [--report <file>]
           [--store <dir>] [-j <n>] [--only <substring>]… [--limit <n>]
           [--memory <size>] [--observer-memory <size>] [--observer-timeout <seconds>]
           [--estimate-base <size>] [--estimate-per-byte <n>]
           [--worker-jobs <n>] [--worker-stack <size>]
slip declare --plan <id or file> --from <file> --out <file>
           [--owned <path>]… [--readonly <path>]…
           [--root <dir>]… [--post <dir>]… [--store <dir>] [--only <substring>]… [--limit <n>]
slip units --plan <id or file> [--post-image] [--key-fields] [--root <dir>]… [--post <dir>]…
           [--store <dir>] [--only <substring>]… [--limit <n>] [--match <substring>]…
slip map   (--plan <id or file> | --db [<name>=]<compile_commands.json>…)
           (--from <qualified name> --to <identifier> [--kind function|variable|class|namespace|enum]
            [--free-in <qualified namespace>]… [--dependent offer|refuse|leave]
            | --transform <file.cpp> [--transform-arg <option>]… [--indivisible])
           --owned <path>… [--readonly <path>]…
           [the store, selection, memory, timeout and worker options of `parse`]
slip rename (--from <qualified name> --to <identifier> [--kind function|variable|class|namespace|enum] | --renames <file>)
           [--free-in <qualified namespace>]… [--dependent offer|refuse|leave]
           (--plan <id or file> | --db [<name>=]<compile_commands.json>…)
           --owned <path>… [--readonly <path>]…
           [--write | --patch <file>] [--candidate-patch <file>] [--relative-to <dir>]
           [--report <file>]
           [[--allow-residue] [--write-unjudged] | --strict-residue] [--allow-unparsed] [--allow-partial] [--allow-errors]
           [--residue-ext <list>] [--findings <n>] [--locate <n>] [--quiet]
           [the store, selection, memory, timeout and worker options of `parse`]
slip reduce --plan <id or file> --round <n> [--store <dir>] [-j <n>]
slip check --plan <id or file> --round <n> --edits <id or file> [--declared <id or file>]
           [--report <file>] [--allow-unparsed] [--residue-ext <list>]
           [--candidate-patch <file> [--relative-to <dir>]] [--findings <n>] [--locate <n>]
           [the store, selection, memory, timeout and worker options of `parse`]
slip apply --result <id> (--write | --patch <file>) [--relative-to <dir>]
           [--allow-residue] [--allow-partial] [--allow-errors] [--store <dir>]
slip apply --recover [--store <dir>]
slip dump  <file>
slip resource --write <dir>
slip toolchain [--json]
slip --version
slip --help
```

`plan`, `parse` and `dump` are M0's; `verify`, `declare` and `units` are
M1's (§8.7 to §8.9); `map`, `rename`, `reduce`, `check` and `apply` are
M2's (§8.11 to §8.14). The M2 commands run a transform. They follow every
rule of this section for options, numbers, sizes and usage errors, and
`map`, `rename` and `check` run their phases as `parse` and `verify` run
theirs (§8.2, §8.7); what they do is specified in `spec/edits.md` §10.

`slip --help` (or `-h`) prints the usage text on standard output and
exits with status 0. `slip --version` prints `slip <version> (kiln
<version>+<9-hex-pin>)` (or `slip <version> (kiln <version>)` without a git
pin); the same string is the `tool` of the worker's `Ready`, and
`<version>+<9-hex-pin>` is written to `Plan.tool_kiln`, `Run.tool_kiln`, and
`TransformRun.tool_kiln`.

An option's value is the next argument, or follows `=` for a long option
(`--store=x`) and directly for `-j` (`-j4`). An option given twice is a
usage error unless it is marked `…` above. `--` ends the options. `<size>`
is a decimal number with an optional suffix `K`, `M`, `G`, `T` (powers of
1024). Paths and `--only` values are byte strings, not required to be
UTF-8.

- **Options** are those above, each command accepting only its own;
  `__worker` accepts the options of §8.4; `resource` accepts `--write`
  and requires it; `dump` accepts
  none (`dump -- <file>` reads a file whose name starts with `-`). An
  argument that starts with `-` (other than `-` and `--`) in option
  position is an option; an option's value is taken whatever it starts
  with. A positional argument is refused except `dump`'s one file. After
  `--` everything is positional. `-j=4` has the value `=4` (malformed).
- **Numbers** are decimal digits only (no sign, no white space, leading
  zeros allowed), at most `u64::MAX`. **Sizes** are a number and an
  optional upper-case suffix; a product above `u64::MAX` is malformed.
  Lower-case suffixes are malformed.
- **Ranges.** `-j`, `--worker-jobs`, `--worker-stack` and
  `--observer-memory` must be at least 1; `--limit`, `--memory`,
  `--observer-timeout`, `--estimate-base`, `--estimate-per-byte`,
  `--round`, `--findings` and `--locate` may be 0.
- **Images.** The k-th `--root` and the k-th `--post` are one root map
  (`spec/verify.md` §5.1); a different number of the two is a usage
  error. None of either is the identity image.
- **Usage errors** are `slip: <message>` and then the usage text, on
  standard error. No command, and `--help`, `-h` or `--version` with an
  argument, are usage errors.

Without `--db name=`, a single database is named `default`; several need
names. A `--db` value is split at its first `=` only if what precedes it is
a non-empty name of ASCII letters, digits, `_`, `-` and `.`; otherwise the
whole value is the path. With several `--db`, an unnamed one or a name
given twice is a usage error, reported before anything is read.

`main` passes a locked standard output and an *unlocked* standard error:
the signal thread, the jobserver and the pool write warnings to standard
error from other threads, and a lock held by the main thread would block
them (the signal path for up to its 15 s bound).

### 8.1 `plan`

Builds the plan (`spec/cdb.md` §7) with Kiln's front-end check, publishes it
to the store (opened shared) and prints, on standard output:

```
plan <plan id>
observers <n>
excluded <reason> <n>          one line per reason of spec/model.md §7, in its order, zeros included
```

The tool answers for the builds the compilation database gives, and for nothing else
(`spec/migrate.md` §1.1).

Main files are hashed on as many threads as CPU tokens can be had without
waiting (§3: the implicit token, then pool tokens while one is idle), at
most `-j`: `Pool::from_env()` (with `-j` if given), then `try_acquire`
until it returns none or `jobs()` tokens are held; the plan is built on
that many threads and the tokens are dropped when the build returns,
before the plan is published.

### 8.2 `parse`

Runs the map phase with the map task (`spec/model.md` §8.5) on the
observers of a plan: each `ok` shard carries the observer's `digests`.

- `--plan <x>`: if `x` is 4 to 64 hexadecimal digits (either case; it is
  lower-cased) it is the prefix of a plan id in the store, which must
  match exactly one plan (none, or several: `Input` error naming them);
  otherwise `x` is the path of a plan file, which is read, validated and
  published to the store (`Store::publish_plan`, which validates it again).
  Commands that run Kiln against the loaded plan (`parse`, `verify`,
  `declare`, `units`, `map`, `rename`, `check`) refuse a plan whose
  `tool_kiln` differs from this binary's Kiln identity (`Input` error naming
  both Kiln identities).
- `--db …`: the plan is built and published as by `plan`, with the same
  output, and then parsed. Exactly one of `--plan` and `--db` is given.
- `--only` keeps the observers whose main file path contains the substring
  (any of them, if repeated), bytes against bytes: the path is the real
  path spelled on disk (`edits.md` §2.1, "One spelling"), so the filter
  matches what `ls` shows, case and all (so does `units --match`); `--limit` then keeps the first `n` in plan
  order. If a non-empty plan is left with no observer, a warning is printed
  and the phase runs over nothing:
  `slip: warning: the selection keeps none of the plan's <n> observer(s); the phase runs over nothing`.

- `--owned <path>…`, `--readonly <path>…` (WP-172):
  parsed, canonicalised to real paths, sorted and checked by the same
  function as `slip declare` (§8.8; `--readonly` without
  `--owned` is a usage error). When `--owned` is given, `parse` encodes the
  `Ownership` record, publishes it as a blob via
  `Store::publish_blob`, and passes its id in `Job.files` to every map job
  so each `ok` shard carries section 43 (`owned_lists`, `spec/model.md`
  §8.10). Without `--owned`, nothing changes: no blob is published and no
  section 43 or `map.owned.*` counter is written.

The store is opened exclusively (§2) before any database or plan is read,
and the signal handling is installed at once
(`signals::install(pool::cleanup_on_signal(store))`, §7.1), so an
interruption while the plan is built also removes the lock. The worker
command is the running executable (`std::env::current_exe`) with the
arguments `__worker`, `--worker-jobs <n>` and `--worker-stack <bytes>`
(both always passed), and with every variable of the coordinator's
environment whose name starts with `KILN_` removed. The round is 0. The
pool is given `-j` (`Pool::jobs`); the tools of the plan; `--worker-jobs`;
`--observer-timeout` (default `DEFAULT_OBSERVER_TIMEOUT`, 0: none); and
`admission::Config::with_budget(B)` with `--observer-memory`,
`--worker-stack` and the two estimate parameters when given. The sampler
is `ProcSampler`. When `B` comes from the system and is 0, a warning is
printed:
`slip: warning: the memory available is unknown; memory admission and caps are off (as with --memory 0)`.
On standard output, after the phase:

```
plan <plan id>                 (not repeated after --db)
selected <n>                   observers the phase ran over
shard <status> <n>             one line per Status of spec/model.md §8, in its order, zeros included
job <end> <n>                  one line per End of spec/model.md §9, in its order, zeros included
wall <seconds, three decimals>
peak_rss <bytes> <main file of the observer it belongs to>      (omitted if no job reported one)
run <path of the run record>
```

`wall` is the run record's `wall_ns`, truncated to milliseconds.
`peak_rss` is the largest `peak_rss` of the run record's jobs (the first
such job on a tie) and its observer's main file; it is omitted when every
job's is 0, or there is no job. The `peak_rss` main-file path and the
`run` record path use the escaping of `spec/verify.md` §7.1.

After that summary, on standard error, one line per observer whose shard is
not `ok`, in plan order: `slip: <status>: <main file>: <first line of the
shard's message>`, from the pool's outcomes (`Summary::outcomes`, §5.6);
the shards are not read again.

`PoolError::Cancelled` returns through `signals::finish` (§7.1), printing
nothing more.

### 8.3 `dump`

Prints the JSON rendering of a container file (`spec/model.md` §10) on
standard output.

### 8.4 The worker

```
slip __worker [--worker-jobs <n>] [--worker-stack <size>] [--findings <n>] [--locate <n>]
```

is `serve` (§5.2) over standard input and output. It is not listed in the
usage text. Nothing but protocol messages may be written to its standard
output.

- `serve` runs with `tool` = the `--version` line, `stack_bytes` =
  `--worker-stack` and `max_jobs` = `--worker-jobs`, over unlocked
  standard input and output. A `serve` error is `slip __worker: <error>` on
  standard error and status 1.
- **The task** is chosen by the job's phase: `map` is the map task
  (`spec/model.md` §8.5), `verify` the verify task (`spec/verify.md` §5).
  A map job with a `transform` (§5.2) is the map task followed, in the
  same parse, by the transform (`spec/edits.md` §8.1): M2. Any task
  opens the job's store (`Job::store_path`, absolute) shared on its
  first job and keeps it for its lifetime; a job naming another store
  replaces it. None writes a file other than through the store, so
  none asks it for a scratch directory.
- **A round's parameters** reach the verify task in the job: `Job.post`
  (§5.2) names the round of the pre shards, the `Declared` and the
  image. A tree image's roots are taken as given (the coordinator made
  them real paths and checked the image). `--findings` (default 64) is
  `limit` and `--locate` (default 16) is `locate` of `spec/verify.md`
  §5; they are the same for every job a worker serves and are the
  worker's own options. The map task ignores them.
- **The verify task**, per job: reads `declared/<id>.decl` from the job's
  store and checks that it is a valid `DECL` whose content id is
  `post.declared`, and that each entry of its `files` exists and is
  spelled as on disk (`spec/edits.md` §2.1); makes the image from `post.image` (for the overlay
  form: reads `overlays/<id>.ovly` and checks it the same way,
  `spec/verify.md` §5.1); then does `spec/verify.md` §5.2. A job
  without `post`, a container that is absent or invalid or has another
  id, and an image that breaks `spec/verify.md` §5.1 are each `Err` (the
  worker answers `Failed`), naming which. For the overlay form that
  includes a declaration `files` entry that does not exist or is not
  spelled as on disk (naming the entry), a blob that is absent, does not
  hash to its name or is not of the overlay's size, and an overlay two of whose entries are one file
  now (both paths named; `spec/verify.md` §5.1 "Loading"); an overlay
  file gone from disk is not one (the observer is `not_parsed` or
  `unverifiable`). The `Declared`, its
  `RuleTable` and an overlay are kept from one job to the next while
  the ids are the same. Of the overlay's `spelling_roles` the worker
  keeps the rows of the observer it read the overlay for; for a job of
  another observer it reads the overlay again, unless no row was dropped
  (`spec/landed/exec/WP-1090.md`).
- **The map task with a `transform`** reads `transforms/<id>.trfm` and
  checks its content id, then that each entry of its ownership exists
  and is spelled as on disk (`spec/edits.md` §2.1); an entry that is not
  is `Err`, naming it, before any parse.
- **The map task with `files`** (WP-172) reads `blobs/<id>`, verifies its
  content digest, decodes the `Ownership` record (v3 form), and verifies
  each entry exists and is spelled as on disk (`spec/edits.md` §2.1); any
  failure is `Err` (`Failed`) before parsing. On an `ok` unit it publishes
  each per-file `OwnedList` blob (skipping ids already published by this
  worker to the open store, clearing that cache on store switch), writes
  section 43 (`spec/model.md` §8.12) and emits the six `map.owned.*`
  counters; if owned-list formation is incomplete (`owned_unkeyed > 0` or
  any post-`Output` `owned_causes`), it publishes no partial blob (`lists`
  is empty) and emits `map.owned.incomplete = 1` plus `map.owned.cause.*`
  counters so Stage 2 enumeration fails closed. A map job with a `script`
  transform forms section 43 under the request's ownership the same way; a
  native `rename` transform does not.
- **A job that does not fit its phase** (a map job with a `post`, a map
  job with both `files` and a `transform`, a verify job with a
  `transform`, a verify job with `files`) is `Err`, naming the field.
- The front end runs under Kiln's stack guard (`spec/model.md` §8.4):
  nesting deeper than the stack ends in Kiln's fatal diagnostic, a
  `diagnosed` shard, instead of aborting the worker.
- The worker keeps Rust's default panic hook: its report goes to the
  attempt's log.

### 8.5 Exit status

| Status | Meaning |
|---|---|
| 0 | The command did what was asked and has nothing to report. For `parse`: every selected observer's shard has status `ok`. For `verify`: the run is verified. |
| 1 | Completed with findings. For `parse`: at least one shard is not `ok`. For `plan`: at least one entry was excluded for a reason other than `not_a_compile`. For `parse --db`: either. For `verify`: the run is not verified. For `declare`: a line of the text is in error. |
| 2 | Usage error (unknown command or option, missing or malformed argument, duplicate or missing configuration names). One line on standard error, then the usage text. |
| 3 | Input error: a database, plan, store or container that cannot be read or is invalid, an image that is refused, or a busy store. One line on standard error: `slip: <what>: <why>`. |
| 4 | For `verify`: the run is incomplete (`spec/verify.md` §7): nothing was found to differ, and not everything could be checked. For `rename` and `check`: the result's state is `incomplete` (`spec/edits.md` §8.5). For a migration: it is published, and commands of a compiler that `--allow-not-compiled` names were not compiled, or another compiler than their own compiled some (`spec/landed/migrate/WP-713.md` §7, §8). |
| 5 | A migration is published with a reader that the comparison of the emitted code does not confirm, as `--publish-unconfirmed` allows for it, or with commands that do not say what they read, as `--allow-not-asked` allows (`spec/landed/migrate/WP-713.md` §8). It wins over 4. |
| 70 | Internal error (a bug): a panic in the coordinator. One line on standard error, `slip: internal error: <message> (<file>:<line>)`, after every live child has been killed and every pool token returned. |
| killed by signal | Interrupted (§7). |

For `map`, `rename`, `reduce`, `check` and `apply` the meanings of
statuses 0, 1, 3 and 4 are spelled out in `spec/edits.md` §10.5; they are
instances of the rows above, and 2, 70 and a signal are as above.

- **Status 1 for `parse`** also when the pool's outcomes are not one per
  selected observer.
- **Input errors.** A store error names the store (the `Unrecognised` and
  `Io` errors already start with a path and are printed as they are); a
  database error is `slip: <path as given>: <detail>`
  (`PlanError::Database`); a plan or container file that cannot be read or
  is invalid is `slip: <path>: <error>`; `--plan` prefixes are
  `slip: plan <prefix>: no plan in the store <root> has an id starting with it`
  and `slip: plan <prefix>: <n> plans have an id starting with it: <ids>`.
  `pool::run` returning `PoolError::Store` or `PoolError::Io` is also
  status 3 (`slip: parse: <error>` for the latter). An ownership or
  declaration `files` entry that does not exist or is not spelled as on
  disk (`spec/edits.md` §2.1) is
  `slip: <container>: ownership: the <owned|readonly> entry <entry> is not spelled as on disk (<spelling>)`,
  or `... does not exist`, before the first job; `<container>` is the
  record's path in the store, the declaration file given, or
  `the request` for `map` and `rename`. Every command that parses
  (`parse`, `verify`, `declare`, `units`, `toolchain`, `map`, `rename`,
  `check`, `migrate run`) exits 3 before opening the
  store, with empty standard output and
  `slip: <var> is set: Slip does not parse under a Kiln check it does not model`,
  whenever a Kiln check switch Slip does not model
  (`KILN_VERIFY_SUBST_FAILED`, `KILN_FN_NAMES_VERIFY`,
  `KILN_VERIFY_WRITTEN_REFS`) is active in the process environment.
- **Status 70.** `run` (every command but `__worker`) installs, once per
  process, a panic hook that prints nothing and records the first panic's
  `<message> (<file>:<line>)`. `run` wraps the command in `catch_unwind`;
  on a panic it calls `process::kill_live_children_now` and
  `jobserver::release_all`, then prints `slip: internal error: <that>` and
  returns 70. A panic on a thread that does not reach `run` (none is known)
  prints nothing. `signals::install`, which `parse` calls later, wraps this
  hook. The hidden `slip __panic` panics on purpose, for the test of this
  status.

### 8.6 Interface

`slip_cli`:

```rust
// lib.rs
pub mod args; pub mod commands; pub mod worker;
pub mod status { pub const OK: u8 = 0; FINDINGS = 1; USAGE = 2; INPUT = 3; INTERNAL = 70; }
pub fn version_line() -> String;                 // "slip <v> (kiln <v>)"
pub fn run(args: &[OsString], out: &mut dyn Write, err: &mut dyn Write) -> ExitCode;

// args.rs
pub const USAGE: &str; pub const DEFAULT_STORE: &str /* ".slip" */;
pub const DEFAULT_WORKER_JOBS: u64 /* 1 */; pub const DEFAULT_WORKER_STACK: u64 /* 1 GiB */;
pub enum Invocation { Version, Help, Plan(PlanArgs), Parse(ParseArgs), Dump { file: PathBuf },
                      Resource { write: PathBuf }, Worker(WorkerArgs), Panic }
pub struct Db { pub name: Option<String>, pub path: PathBuf }
pub struct PlanArgs { pub dbs: Vec<Db>, pub store: PathBuf, pub jobs: Option<usize> }
pub enum PlanSource { Plan(OsString), Db(Vec<Db>) }
pub struct ParseArgs { pub source: PlanSource, pub store: PathBuf, pub jobs: Option<usize>,
                       pub only: Vec<Vec<u8>>, pub limit: Option<u64>, pub memory: Option<u64>,
                       pub observer_memory: Option<u64>, pub observer_timeout: Option<u64>,
                       pub estimate_base: Option<u64>, pub estimate_per_byte: Option<u64>,
                       pub worker_jobs: u64, pub worker_stack: u64 }
pub struct WorkerArgs { pub worker_jobs: u64, pub worker_stack: u64 }
pub struct UsageError(pub String);
pub fn parse(args: &[OsString]) -> Result<Invocation, UsageError>;
pub fn parse_size(text: &str) -> Option<u64>;

// commands.rs
pub fn dispatch(invocation: Invocation, out: &mut dyn Write, err: &mut dyn Write) -> ExitCode;

// worker.rs
pub struct ParseTask;  impl ParseTask { pub fn new() -> ParseTask; }  impl Task for ParseTask;
pub fn main(args: &WorkerArgs) -> ExitCode;
```

The commands of M1 add (§8.7 to §8.9):

```rust
// lib.rs
pub mod declare; pub mod image; pub mod locate; pub mod units; pub mod verify_cmd; pub mod verify_job;
pub mod status { pub const INCOMPLETE: u8 = 4; pub const UNCONFIRMED: u8 = 5; }

// args.rs
pub const DEFAULT_FINDINGS: u64 /* 64 */; pub const DEFAULT_LOCATE: u64 /* 16 */;
pub enum Invocation { /* … */ Verify(VerifyArgs), Declare(DeclareArgs), Units(UnitsArgs) }
pub struct ImageArgs { pub roots: Vec<PathBuf>, pub posts: Vec<PathBuf> }       // equal lengths
pub struct RunArgs { /* the options `parse` and `verify` share: */
                     pub store: PathBuf, pub jobs: Option<usize>, pub only: Vec<Vec<u8>>, pub limit: Option<u64>,
                     pub memory: Option<u64>, pub observer_memory: Option<u64>, pub observer_timeout: Option<u64>,
                     pub estimate_base: Option<u64>, pub estimate_per_byte: Option<u64>,
                     pub worker_jobs: u64, pub worker_stack: u64 }
pub struct VerifyArgs { pub plan: OsString, pub round: u64, pub declared: Option<PathBuf>, pub image: ImageArgs,
                        pub findings: u64, pub locate: u64, pub report: Option<PathBuf>, pub run: RunArgs }
pub struct DeclareArgs { pub plan: OsString, pub from: PathBuf, pub out: PathBuf, pub image: ImageArgs,
                         pub store: PathBuf, pub only: Vec<Vec<u8>>, pub limit: Option<u64> }
pub struct UnitsArgs { pub plan: OsString, pub post_image: bool, pub image: ImageArgs, pub store: PathBuf,
                       pub only: Vec<Vec<u8>>, pub limit: Option<u64>, pub matches: Vec<Vec<u8>> }
pub struct WorkerArgs { pub worker_jobs: u64, pub worker_stack: u64, pub findings: u64, pub locate: u64 }

// image.rs — spec/verify.md §5.1
pub struct RootMap { pub subject: Vec<u8>, pub post: Vec<u8> }
pub struct Image { /* root maps, sorted */ }
pub enum ImageError { NotAbsolute(Vec<u8>), IsRoot, NotNormal(Vec<u8>) /* a trailing `/`, an empty, `.` or `..` component */,
                      Nested { inner: Vec<u8>, outer: Vec<u8> }, Duplicate(Vec<u8>), NotUtf8(Vec<u8>), EqualsInPost(Vec<u8>) }
impl Image {
    pub fn identity() -> Image;
    pub fn new(maps: Vec<RootMap>) -> Result<Image, ImageError>;     // the checks of §5.1 that need no file system
    pub fn from_args(args: &ImageArgs) -> Result<Image, String>;     // each directory made a real path, then `new`
    pub fn from_post(store: &Store, post: &PostImage) -> Result<Image, String>;   // a job's image (tree form; the overlay is `Err` until M2)
    pub fn to_post(&self) -> PostImage;                                           // what the coordinator puts in the job
    pub fn maps(&self) -> &[RootMap];
    pub fn is_identity(&self) -> bool;
    pub fn command(&self, command: &Command) -> Command;             // the post command: `post_command(..).command`
    pub fn post_command(&self, command: &Command) -> PostCommand;    // with the prefix maps and G5's conflict
    pub fn to_subject(&self, real: &[u8]) -> Vec<u8>;                // the subject path of a real path
    pub fn under_subject(&self, real: &[u8]) -> bool;                // guard G1 (by identity)
    pub fn resolver(&self) -> Resolver<'_>;                          // "under a root" by identity, with caches
    /// One parse of an observer's image with the walk's input: `Pre` is the observer's command and
    /// real paths, `Post` the post command and subject paths. `f` runs on the front end's thread when
    /// the unit has no error (`slip_digest::map::with_input`, whose `Err` is this function's). The
    /// shard is the parse task's, with the plan's observer id on either side.
    pub fn parse<R: Send>(&self, observer: &Observer, side: Side, phase: Phase, round: u64,
                          f: impl FnOnce(&slip_digest::Input<'_>) -> R + Send) -> Result<(Shard, Option<R>), String>;
    /// `parse`, with the unit's `slip_kiln::Lookups` (guard L1) beside `f`'s result.
    pub fn parse_looking<R: Send>(&self, observer: &Observer, side: Side, phase: Phase, round: u64,
                                  f: impl FnOnce(&slip_digest::Input<'_>) -> R + Send)
                                  -> Result<(Shard, Option<(R, slip_kiln::Lookups)>), String>;
}
pub enum Side { Pre, Post }
/// spec/verify.md §5.1: the post command; `maps` the (post prefix, prefix as written) pairs it ends
/// with as `-fmacro-prefix-map=` words, longest post prefix first; `conflict` G5's reason when the
/// pairs, or a prefix map of the command's own, cannot give every spelling back (§5.3).
pub struct PostCommand { pub command: Command, pub maps: Vec<(Vec<u8>, Vec<u8>)>, pub conflict: Option<String> }
/// spec/verify.md §5.1 "Under a root", one job's checks.
pub struct Resolver<'i> { /* the roots' identities; caches by directory */ }
impl Resolver<'_> {
    pub fn under_subject(&mut self, real: &[u8]) -> bool;                              // G1
    pub fn under_post(&mut self, real: &[u8]) -> bool;                                 // O2, tree form
    pub fn looked_in_subject(&mut self, directory: &[u8], lookups: &slip_kiln::Lookups) -> Option<String>;   // L1's reason
}
pub fn show_path(path: &[u8]) -> String;                             // a path in a reason (spec/verify.md §5.3)

// worker.rs
pub struct MapTask;     impl Task for MapTask;                       // spec/model.md §8.5
pub struct VerifyTask;  impl Task for VerifyTask;                    // spec/verify.md §5; makes the `Params`
pub struct PhaseTask;   impl Task for PhaseTask;                     // §8.4: by `job.phase`
impl PhaseTask { pub fn new(limit: u64, locate: u64) -> PhaseTask; } // the worker's `--findings`, `--locate`
// verify_job.rs
pub struct Params { pub pre: u64 /* Job.post.pre */, pub declared: Declared, pub image: Image, pub limit: usize,
                    pub locate: usize }
pub fn verify(store: &Store, job: &Job, params: &Params) -> Result<Shard, String>;   // spec/verify.md §5.2
// locate.rs — spec/verify.md §6.1 "Interface"
// declare.rs — spec/verify.md §2.3 "Interface", and the command:
pub fn main(args: &DeclareArgs, out: &mut dyn Write, err: &mut dyn Write) -> ExitCode;   // §8.8
// units.rs
pub fn main(args: &UnitsArgs, out: &mut dyn Write, err: &mut dyn Write) -> ExitCode;     // §8.9
// verify_cmd.rs
pub fn main(args: &VerifyArgs, out: &mut dyn Write, err: &mut dyn Write) -> ExitCode;    // §8.7
```

`ParseTask` is replaced by `MapTask`; the worker serves `PhaseTask`.
`ParseArgs` becomes `{ source: PlanSource, run: RunArgs }`.

`worker.rs` has one function that makes the `Params` of a verify job,
from `job.post` (`pre`, the `Declared` read from the store by its id,
the image by `Image::from_post`), the job's store and the worker's
`findings` and `locate`. `verify_job::verify` and everything under it take their
parameters from `Params` and read neither the job's `post` nor the
worker's arguments.

M2 adds (§8.11 to §8.14):

```rust
// lib.rs
pub mod transform_cmd; pub mod stages;
// args.rs — spec/edits.md §10
pub enum Invocation { /* … */ Map(MapArgs), Rename(RenameArgs), Reduce(ReduceArgs), Check(CheckArgs), Apply(ApplyArgs) }
// image.rs — spec/verify.md §5.1, the overlay form (WP-074)
impl Image {
    pub fn overlay(id: Digest, overlay: std::sync::Arc<slip_model::Overlay>) -> Image;
    pub fn overlay_id(&self) -> Option<Digest>;
}
// worker/post.rs — the blobs one verify job loads (spec/verify.md §5.1 "Loading")
pub struct Loaded<'o>;
// worker.rs: MapTask runs a map job with `transform` (worker/transform.rs)
```

For an image of the overlay form `maps()` is empty, `is_identity()` is
false, `command` returns the command as it is, `to_subject` is the
identity and `under_subject` is false: no path is rewritten and guard G1
has nothing to refuse. The image holds no blob: a verify job loads the
blobs its observer reads (`Loaded`) and parses the post-image with them
(`spec/verify.md` §5.1); `Image::parse` with `Side::Post` of an overlay
image is `Err` (`spec/landed/exec/WP-074.md` §2).

`slip census start-up` is in `spec/landed/exec/WP-651.md`.

### 8.7 `verify`

Runs the verify phase (`spec/verify.md` §5) for one round over the
observers of a plan, and prints the run's report (`spec/verify.md` §7).

- `--plan` as for `parse` (§8.2). There is no `--db`: the plan is the one
  the map phase ran over.
- `--round <n>` (default 0) names the round. The pre shards are always
  those of phase `map`, round 0. A round that was run before is run again
  and its shards replaced, unless it is the round of a transform's run
  (§2), which is refused.
- `--declared <file>` is a `DECL` container (`slip declare` writes one);
  without it the declared changes are `Declared::none()`.
- `--root`, `--post`: the image (§8). Each directory is made a real path
  (`std::fs::canonicalize`); the image is then checked
  (`spec/verify.md` §5.1).
- `--findings`, `--locate`: `limit` and `locate` of `spec/verify.md` §5.
- `--report <file>`: the JSON report is written there (to a file beside
  it, then renamed).
- `--strict-names`: name-derived string notes (`names_changed`) become findings
  (`spec/verify.md` §7.1).
- `--strict-strings`: stringised macro-argument notes (`strings_changed`)
  become findings (`spec/verify.md` §7.1, WP-188).
- The other options are those of `parse`, with the same meaning.

In this order: the store is opened exclusively and the signal handling
installed, as for `parse`; the plan is resolved; the declared file is
read, validated and published (`Store::publish_declared`; the container
of `Declared::none()` when there is no `--declared`); the image is made;
the store is asked for the plan's latest map run (`Store::latest_run`);
the selection is made as for `parse`, with the same warning; the phase is
run (`pool::run_with`, phase `verify`, with the `post` of the round); the report is made and printed.

Input errors (status 3), each `slip: verify: <message>` unless a form of
§8.5 applies:

| When | Message |
|---|---|
| the declared file cannot be read or is not a valid `DECL` | `slip: <path>: <error>` |
| a `--root` or `--post` cannot be made a real path | `image: <path as given>: <error>` |
| the image is refused | `image: <ImageError>` |
| the store has no run record of phase `map` for the plan | `plan <id> has no map run in the store <root>; run slip parse first` |
| the plan or its latest map run record was made with another Kiln identity (`tool_kiln`) | names both the recorded `tool_kiln` and the running binary's `tool_kiln` (`plan <id> was made with kiln <recorded>, but this slip links kiln <current>; ...` or `plan <id>'s latest map run was made with kiln <recorded>, but this slip links kiln <current>; ...`) |
| `<store>/existing/<declared id>` exists and names another map run than the plan's latest map run (WP-172) | `the existing entries of <file> were enumerated from map run <a>; the plan's latest map run is <b>; run slip declare again` (status 3 before any job starts; a corrupt record also fails closed with status 3; a `DECL` with no record runs as it is) |
| the store has a transform run record of the plan and this round | `round <n> of plan <id> is the round of a transform's run; slip verify does not replace its shards` |

The worker command is that of `parse` followed by `--findings <n>` and
`--locate <n>`, both always passed. Every job of the run carries the same
`post` (§5.2): `pre` 0, the id of the published `Declared`, and the image
as a tree (`Image::to_post`).

**The report.** For each selected observer in plan order the command
reads its shard of phase `verify` and this round, decodes it, and takes
it as this run's only if its content id is the `shard` of the observer's
last `Job` entry in the run record the pool returned
(`spec/verify.md` §7). For an observer whose verify shard is `diagnosed`
or `rejected` it reads the map shard for its status. When the run has
rules, the command also runs the bounded-memory cross-observer ownership
fold (`spec/verify.md` §9.6) over the `ok` verify shards of this run
(reading each distinct `OwnershipList` blob from `blobs/` once, failing
closed on any missing, hash-mismatched, or invalid blob, partitioning
entries under `<store>/tmp/`, and attaching the fold result to the
report). Each observer goes to `slip_verify::run::Report::add_at` (or
`add_failed_at` when an ownership list blob fails to load). Standard
output and standard error are those of `spec/verify.md` §7.1 (with §9.4,
§9.6 and §10.5); `wall` and `peak_rss` are computed as for `parse`.

Exit status: 0 for a verified run, 1 for one not verified, 4 for an
incomplete one (§8.5). A run over an empty selection is incomplete.

### 8.8 `declare`

Makes a `Declared` from the text of `spec/verify.md` §2.3 and writes it
as a `DECL` container to `--out`.

- `--plan`, `--only`, `--limit`, `--root`, `--post` as for `verify`. The
  selection must keep at least one observer and at most 64 (an input
  error otherwise, naming the number): every selected observer is parsed
  here, in this process, one after another.
- `--owned` and `--readonly` (each repeats) are the run's files
  (`spec/verify.md` §2.1, `spec/edits.md` §2.1): each entry is made a
  real path (its symbolic links resolved) and the lists are sorted with
  no two equal, as `map` and `rename` make them (§10.1 step 2 of
  `edits.md`); they are subject paths. A text with a `relocate` line and
  no `--owned` is a usage error, `slip: a relocate line needs the run's
  files: --owned`, given after the text is read and before anything else
  (the store, the plan, a parse); there is no default. `--readonly`
  without `--owned` is a usage error. An entry that does not exist and one
  given in both lists once resolved (`<path>: given as --owned and as
  --readonly`) are input errors (`edits.md` §10.1).
  Without a `relocate` line the options may be left out; given, they are
  checked and not written. The container's `files` are these lists when
  it has a rule, and none otherwise (`spec/verify.md` §2, rule 6).
- The store is opened shared; no shard is written, and none is read
  without an `enumerate` line (WP-172).
- With an `enumerate` line (`spec/verify.md` §2.3, WP-172 Stage 2):
  - `--existing-list <file>` writes a human-reviewable listing beside
    `<file>` and renames it into place (first line `source <map run>
    files <files id> observers <n> lists <n>`, then one line per entry
    sorted by `(name, key)`: `whole`, `entity`, `local`, `given`,
    `unlisted`, `members`, `opening`, where `given` names an `existing`
    entry the enumeration did not list itself, `members <key, 16 hex>
    <name> <entries>` reports each space in a produced space's scope
    overridden by an explicit `members` line, printing `0` entries when
    the space is not moved, is `unlisted`, or is a moved overridden space
    whose members are all produced or `unlisted` (or has no direct
    members), and `opening <key, 16 hex> <name> @ <file>` reports each
    empty pre-existing owned namespace opening recorded in
    `Declared.existing_openings` (WP-223)). `--existing-list`
    without `enumerate` is a usage error.
  - `--members-only` disables whole-namespace entries (W6: every target
    space is enumerated by its members). `--members-only` without
    `enumerate` is a usage error.
  - `-j <n>` / `--jobs <n>` caps CPU tokens acquired without waiting
    (as `slip plan` does, §8.1) for reading round-0 map shards and the
    two enumeration passes over distinct `OwnedList` blobs.
  - The command reads the round-0 map shard of **every observer of the
    plan** (not only `--only`/`--limit`). An observer with no shard or a
    non-`ok` shard contributes nothing and is counted in `skipped`. Any
    missing map run, corrupt/mismatched shard, `ok` shard without
    section 43 (`the map shard of <main file> has no owned lists; run
    slip parse with --owned`), section 43 with mismatched `files` id
    (naming both ids), `ok` shard with incomplete owned lists
    (`map.owned.incomplete > 0`, `map.owned.unkeyed > 0`, or any
    `map.owned.cause.* > 0`), or missing/corrupt/hash-mismatched/wrong-
    scheme `OwnedList` blob (naming the list id and the first observer
    in plan order that names it) is an input error (status 3) and
    **nothing is written** (`--out`, `--existing-list`, and
    `<store>/existing/` are untouched).
  - Enumeration runs before resolving `created`/`placed` lines in
    post-images. On success, `<store>/existing/<declared id>` is
    published with the latest map run id, `files` id, and counts.
- For each selected observer, in plan order: the pre-image is parsed and
  its unit records taken (`slip_digest::records`), with no rules; if the
  text has a `relocate` with a parent, the post-image is parsed with no
  rules (a `created` line is resolved only in the records under the
  rules, `spec/verify.md` §2.3); if it has a `created` or `placed` line,
  the post-image is parsed again with the rules (and any `existing`
  lists) the file gave and
  the run's files, each buffer decided by the subject path of its real
  path as the verify job decides it (`spec/verify.md` §2.1). A `kept`
  line is resolved in the pre-images' records with no rules (WP-220 fix
  round 2, `spec/verify.md` §2.3: a stayer the edit moved binds there and
  is stale in verify, not refused here), and so is a `stayer` line (WP-220
  fix round 4, its cover written into `kept`); only when a `kept` line names no unit of
  them, and no post-image parse with no rules was made, are the
  post-images parsed with no rules, for the message's `placed` hint.
  Every
  post-image parse of `declare` and `units --post-image` with an image
  other than the identity is checked by the guards of the verify job
  that need only that parse, in its order: G1, L1, G4, G5 and G6
  (`spec/verify.md` §5.3); a failure is an input error, `slip:
  <command>: <main file>: <the guard's reason>`.
  Why these, and why not O2: what the two commands take from the
  post-image (its names, and the `created` keys, decided by ownership
  of each file's subject path) is right only if the parse saw what the
  subject's edited tree would show, which G1, L1, G5 and G6 establish
  for the verify job (`spec/verify.md` §5.1, "Why a wrong `verified`
  cannot come of it"). Without them, a post tree that reached into the
  subject (G1, L1), mapped a spelling wrongly (G5), stood for a subject
  path through other links (G6 (i), (ii)), or found a file beside itself
  that is not beside the subject (G6 (iii)) would give the names and
  keys of another tree. The layout that would mislead `created`: a
  subject whose `inc` is a link to `dep`, `dep` read-only, and a post
  tree that copied `inc` as a directory; the post file `post/inc/d.h`
  stands for `s/inc/d.h`, under no read-only entry, and the entities of
  `dep`, renamed by the edit, would be written `created`. O2 holds by
  construction: the two commands parse the pre-image themselves, in the
  same run and from the same files, with no map phase to drift from.
  With the identity image no guard is run: G1, L1, G5 and G6 hold
  trivially there, and G4 concerns a response file read after the map
  phase, which these commands do not have. A declaration is a claim in
  any case: `slip verify` runs every guard again on its own parses, so
  a guard these commands did not run could make a run `incomplete`,
  never wrongly `verified`.
  An image of an observer that does not parse `ok` contributes no record
  and is a warning: `slip: warning: declare: <main file>: the <pre|post>-image is <status>`.
- With a `relocate` or `existing` line, the pre-image's walk also gives
  its `Facts` under the run's files (`spec/verify.md` §2.3:
  `DependencyEntity`, the rules of undefined friends), each buffer decided
  by the subject path of its real path. An `--owned` entry that covers no
  file a selected pre-image read (WP-053 review F2: `--owned <post tree>`)
  is a warning, the status unchanged: `slip: warning: declare: --owned
  <real path> covers no file the selected observers' pre-images read`.
- The records of all selected observers together are the sets of
  `spec/verify.md` §2.3. Records of one `KeyId` from several observers
  are one record (except that local units retain the files their
  declarations lie in, merged across all matching records of that key).
- An `@<hex>` entity (design 224r §2) is a prefix of a **unit id**
  (`spec/model.md` §3.1), resolved by `slip_model::unit_ref::resolve`
  over the unit ids of the line's set of records (`Record::unit_id`, from
  `slip_digest::query::unit_id_of`, the function the fold's unit keys
  take theirs from): a TU-local record's (`Record::tu_local`: internal
  linkage or in an unnamed namespace, a using-declaration in an unnamed
  namespace included) is `local_unit_key(KeyId, f)`, `f` the file of its
  first declaration in its translation unit, so a `static` declared in a
  header and defined in two files is one id, the header's; any other
  record's is its `KeyId` (a using-declaration or a namespace alias
  outside unnamed namespaces, local in the sense of WP-144 but not
  TU-local, included). A TU-local unit id hashes an absolute path: it is
  per checkout, and a declared file or policy that carries one is not
  portable (in another tree it is `NoUnit`, with the hint below). One id: the records it is the id of. Two or
  more: `Ambiguous`, ``<n> unit ids of the <set> start with `@<hex>`:
  @<id>, …``, each id in full (64 digits), ascending. None: `NoUnit`,
  ``no unit of the <set> has a unit id `@<hex>…` ``; when the digits start the
  raw `KeyId` of TU-local records, it adds `; it starts the KeyId of
  TU-local units, which a unit id names: @<id> (<file>), …`. A raw
  `KeyId` of a TU-local unit never binds.

Standard output:

```
declared <id of the container>
rules <rules_id> <n>
changed <n>
created <n>
removed <n>
kept <n>
existing <n>           when either `existing` list is not empty (WP-144)
existing_local <n>     when either `existing` list is not empty (WP-144)
existing_openings <n>  when `existing_openings` is not empty (WP-223; written by `slip declare` only from `enumerate`)
enumerated <whole> <keys> <local> from <lists> lists of <observers> observers, <skipped> without an ok map shard   with `enumerate` (WP-172)
members <key, 16 hex> <name> <entries>   one per space in a produced space's scope overridden by an explicit `members` line (0 entries when not moved, `unlisted`, or a moved overridden space whose members are all produced or `unlisted`, or empty), sorted by `(name, key)` (WP-172)
<word> <key, 16 hex> [<kind>] <name> pre|post   one per `changed`, `removed`, `kept`, `created` and `placed` line, in file order: the unit it bound and the images it was bound in (WP-220 fix round 2)
stayer <key, 16 hex> [<kind>] <name> pre => <cover, 16 hex> own|owner|unfit   one per `stayer` line, in file order with the lines above: the unit it bound and its cover (`spec/verify.md` §2.3; WP-220 fix round 4)
```

`kept <n>` counts `Declared.kept`, the `placed` keys included, and
`created <n>` counts `Declared.created`, the `placed` keys included.

A `relocate` line that writes no rule (`spec/verify.md` §2.3: an entity
with C language linkage moved without a new name) is said on standard
error, one line per such `relocate` line in file order, before the
standard output, the status unchanged: `slip: note: <text file>:<line>:
the entity has C language linkage and keeps its name: the move changes
no key, and the line writes no rule`. It adds nothing to the count
`rules`.

An error of §2.3 is `slip: <text file>:<line>: <error>: <detail>` on
standard error, status 1, and nothing is written. Before the container is
written, every `stayer` line's cover must be in its `kept` list
(`spec/verify.md` §2.3, WP-220 fix round 4): a stayer whose cover is not
is `slip: declare: stayer <key, 16 hex> is covered by no kept key` on
standard error, one line per such stayer, status 2, and nothing is
written. It is a check of the command against itself (a cover dropped
between resolution and the container), not of the text. An unreadable text
file, a text that is not UTF-8 and an unwritable `--out` are input
errors.

### 8.9 `units`

Prints the unit records of the selected observers, for a person writing a
declared file or reading a report.

- `--plan`, `--only`, `--limit`, `--root`, `--post` as for `declare`,
  with the same bound on the selection and the same in-process parses.
- Without `--post-image` the pre-image's records are printed; with it,
  the post-image's (no rules).
- `--name <target>` (repeats; design 224r §5) keeps the records the
  fold's name step binds `stay <target>` to (`spec/migrate.md` §7 step
  4): the target is trimmed of blanks and loses one leading `::`, and a
  record is kept when its designator (`slip_model::designator`, from
  `Keys::designator`, the fold's own) has a rendering byte-equal to it,
  through the fold's `designator::Index`. A record with no designator
  (a class member, a shadow, a using-declaration at class or block scope,
  a part unit, a derived unit: an implicit instantiation, an implicit
  special member, a builtin) is never kept, and
  no label, wildcard or `@` form is read: what the fold would bind by its
  label step is not listed. Repeated, the union. It answers "what will
  `stay <target>` bind"; a policy writer and the verify harness read the
  pre-image's (`spec/verify.md` §2.3).
- `--match` keeps the records whose name contains the substring (any of
  them, if repeated), after `--name`.

One line per **unit id** (`spec/model.md` §3.1, `Record::unit_id`, the
fold's), sorted by `(name, unit id)`, records of one unit id from several
observers once: a TU-local record (§8.8) has the unit id of the file of
its first declaration in its translation unit (a `static` declared in a
header and defined in two files is one line, the header's id; one
declared first in each `.cpp` is a line per file), and a TU-local record
of no file is one line whose id is `-`; any other record is one line, its
id its `KeyId`:

```
<unit id, 16 hexadecimal digits> <kind> <declared|derived|tu> <flags> <name>
```

The unit id is printed by its first 16 digits; when two ids of the
listing share them, each such id is printed in full (64 digits,
`unit_ref::short_labels`). `<flags>` is `-`, or `i` for an indeterminate
unit and `f` for a fallback key (both: `if`). `<name>` and the fields
below are written as `spec/verify.md` §7.1 writes a path (a byte below
0x20, 0x7f, a backslash, a C1 control or a byte that is not UTF-8 is
`\xNN`). Status 0; an observer that does not parse is the warning of
§8.8.

With `--fields` (design 224r §2), each line is tab-separated, for a
program to read:

```
<unit id, 64 hex> \t <KeyId, 64 hex> \t <kind> \t <declared|derived|tu> \t <flags> \t <designator> \t <file> \t <name>
```

- `<designator>`: the designator's full rendering (every inline segment
  written, an unnamed one as `(anonymous namespace)`), or `-` for none.
- `<file>`: for a TU-local unit, the file its unit id is of (its first
  declaration's in its translation unit); `-` otherwise.
- `--fields` and `--key-fields` together are a usage error.

With `--key-fields` (WP-220 fix round 3), each line also gives two fields
of the unit's `Key` (`spec/digest.md` §3), before the name:

```
<key, 16 hexadecimal digits> <kind> <declared|derived|tu> <flags> <parent> <simple name> <name>
```

- `<parent>`: `root`, `c_linkage`, `builtin`, or the first 16
  hexadecimal digits of the parent unit's `KeyId`.
- `<simple name>`: the `Key`'s name. An identifier is its spelling,
  written as `<name>` is; any other form is `#<form>:<the name's
  encoding, lower-case hexadecimal>` (`<form>` as `digest-kinds.md` §3.2
  names it), so two fields are equal exactly when the names are.
- Both are `-` for a fallback key (no `Key`).

They are the records the walk keys the unit by, not a reading of
`<name>`: they tell which units share a parent and a name. (The verify
harness of WP-220 used them to bind a `stay` target until design 224r
§5, which binds by `--name`.)

### 8.10 `resource`

`slip resource --write <dir>` writes the resource files embedded in this
build (`spec/api.md` §2.1, `slip_script::resource`) under `<dir>`:
`<dir>/include/slip/meta.h` and `<dir>/include/slip/__intrinsics.h`, byte
for byte. Directories that do not exist are made. A file already there is
replaced: each is written to a temporary file beside it and renamed over
it, so a reader sees the old bytes or the new ones. Nothing else under
`<dir>` is touched. Nothing is printed on standard output; the status is 0.

- A directory that cannot be made or a file that cannot be written is
  status 3, `slip: <path>: <error>`, where `<path>` is the one that
  failed. Files written before the failure stay.
- `resource` without `--write`, `--write` twice, or a positional argument
  is a usage error.

The directory written is a resource directory: pointing
`$SLIP_RESOURCE_DIR` at it makes it the one the running Slip uses
(`spec/api.md` §2.1 rule 1).

### 8.11 `map` and `rename`

`slip map` runs the map phase of a transform over a plan, in a new round
(§2): each job carries the transform request's id (§5.2), and each `ok`
shard carries `digests` and `edits` (`spec/edits.md` §4). It builds the
request from its options, publishes it, and prints the request's id and
the round. `--from`/`--to` name the native rename (`spec/edits.md` §9);
`--transform` names a transform unit of `spec/api.md` (M3,
`docs/wp/WP-092.md`). Normative text: `spec/edits.md` §10.1.

`slip rename` is the whole run of a native rename: `map`, `reduce`,
`check` and, when asked and permitted, `apply` (`spec/edits.md` §8,
§10.1). `--renames` names a file of `rename` lines, all of them one run
(`spec/landed/edits/WP-1005.md`).

### 8.12 `reduce`

Reads the map shards of a transform's round and publishes the edit set
and its declared changes (`spec/edits.md` §5, §6, §10.2). It parses
nothing and starts no worker.

### 8.13 `check`

Takes an edit set of a round, builds the overlay (`spec/edits.md` §7.1),
runs the verify phase of that round with jobs whose `post` names the
round itself as `pre`, the edit set's declared changes and the overlay
(§5.2), folds rule agreement, spellings, and cross-observer ownership
(`spec/verify.md` §9, §9.6, §10), scans for residue and publishes the
result (`spec/edits.md` §8, §10.2). Its verify phase is `verify`'s (§8.7)
in everything but where the image and the pre shards come from, and its
report is `spec/verify.md` §7.1 with the additions of §9, §9.6 and §10
there; any ownership conflict or unkeyable entry makes the run
`not_verified`, so `slip apply --write` (§8.14) refuses it.

### 8.14 `apply`

Writes the post-image of a published result to the working tree, or as a
patch; `--recover` finishes an interrupted write (`spec/edits.md` §7.2,
§7.3, §10.2).

### 8.15 `toolchain`

`slip toolchain [--json]` queries Kiln's own host toolchain selection
(`kiln_driver::toolchain::Toolchain` for the host target in the process's
environment: `PATH`, `KILN_LLVM_DIR`, `KILN_RESOURCE_DIR`) and prints it
to standard output, exiting with status 0.

- With `--json`, standard output is one JSON object with keys: `target`
  (string), `kiln_pin` (9-hex-digit string compiled into `slip`),
  `clang_compat` (integer: Kiln's default `-fclang-compat` major),
  `llvm_dir` (string or null), `llvm_major` (integer or null), `clangxx`
  (string or null: `clang++` of Kiln's selected LLVM installation),
  `libcxx_include_base` (string or null; `<base>/c++/v1` from Kiln
  WP-4157's `Toolchain::libcxx_include_base()` accessor, canonicalized
  when present on disk — not derived from `system_include_specs`),
  `libcxx_include_dirs` (ordered array of canonicalized existing libc++
  include directories from Kiln WP-4157's `Toolchain::cxx_stdlib_dirs`,
  including any per-target directory), `gcc` (null or object with
  `path`, `triple`, `version`), `libstdcxx_include_dirs` (ordered array
  of canonicalized existing libstdc++ include directories from
  `Toolchain::cxx_stdlib_dirs`), `resource_dir` (string), and `search`
  (ordered array of four objects
  `{"flags":[...],"quote":[...],"angled":[...]}` for the probe flag sets
  `[]`, `["-nobuiltininc"]`, `["-stdlib=libc++"]`, and
  `["-stdlib=libc++","-nobuiltininc"]`, taken verbatim from Kiln's
  lookup log for an empty C++ file parsed through the transform's parse
  entry).
- Without `--json`, standard output is one `<key> <value>` line per
  field (`target`, `kiln_pin`, `clang_compat`, `llvm_dir`, `llvm_major`,
  `clangxx`, `libcxx_include_base`, `gcc`, `resource_dir`), using
  `missing` when absent.
- Any unknown option, repeated `--json`, or positional argument is a
  usage error (status 2).
- If Kiln's toolchain query or lookup-log search probe fails (for example,
  an invalid `KILN_LLVM_DIR`, missing `KILN_RESOURCE_DIR` predefines, or
  an unusable probe scratch directory), `slip toolchain` reports the
  error on standard error and exits with status 3.

## Tests

- `crates/slip_exec/tests/jobserver.rs` — §3, §3.1 against fifos and
  pseudo-terminals made by the tests (never the host pool): `MAKEFLAGS`
  parsing, the defaults, no jobserver and an unusable one, `-j`, pool +
  implicit bound on both transports, a freed implicit token waking a waiter,
  release on drop, error and panic, `try_acquire`, channel requests,
  abandoned requests, `release_all` exactly once, a server that ends, other
  character devices, `status` and `refill` and their refusal of a character
  device. `crates/slip_exec/src/jobserver/tests.rs` has the end of a pool at
  the moments a test from outside cannot hit, and the wait after a read in
  vain.
- `crates/slip_cli/tests/jobserver.rs` — §3 through whole `slip parse` runs
  on both transports: every slot back after each of 420 runs, early error
  exits included; the jobs at once; `SIGKILL`, `SIGTERM` and `SIGINT` while
  slots are held; a server that ends during a run; an unusable jobserver,
  plain and strict; other character devices; the controlling terminal, and
  the `SIGTTIN` of a background process group; the threads of `migrate run`
  that read shards, beside 0, 2 and 12 slots; the reduce threads and the
  jobs of `migrate run` with `-j 8` beside 2 slots, and its patch with that
  and with `-j 1`.
- `crates/slip_exec/tests/process.rs` — §4, §4.1: the process group, a kill
  reaching grandchildren, kill reasons, timeout, the rss cap on fake
  samples, `/proc` sampling, the wrapper's transparency and the cap, a zero
  cap, no `sh`, and the table from spawn to reap. The unit tests of
  `crates/slip_exec/src/process.rs`: a shutdown that kills, reaps and
  refuses spawns, including a spawn that was in flight, and the immediate
  kill, both on a private table.
- `crates/slip_exec/tests/signals.rs` — §7, §7.1 against a re-executed probe
  holding the implicit token, a 4-token pool and 5 children, with a sixth
  job waiting: `SIGTERM` and `SIGINT`, a dead stderr reader, signals
  between spawns, a panicking callback, a second signal and the bound.
- `crates/slip_exec/tests/store.rs` — §2, §2.1: initialising absent and
  empty directories, refusing unrecognised and other-version ones, an
  absolute root, every path of the layout, validation on publish, atomic
  replacement under a concurrent reader, `find_plan`, `latest_run`, `Busy`
  against a re-executed lock holder and within one process, the takeover of
  a dead pid's lock with stale files and scratch directories removed, an
  unreadable lock, `Shared` neither locking nor cleaning,
  `remove_entries_of`, `Drop` and `cleanup_on_signal`. The lock holder's
  output is read on a thread and every wait for it, and for its exit, is
  bounded (1 min).
- `crates/slip_exec/tests/worker.rs` — §5.1, §5.2, §5.5: hand-written bytes
  and round trips of every message, rejections, frames, `serve` in process
  (validation of the task's shard, clipping, a panic ending the worker,
  `max_jobs`, `Exit`, bad input), and the fake worker as a child process
  for every behaviour of its table.
- `crates/slip_exec/tests/admission.rs` — §6, §6.1 with numbers only:
  the budget formula and its edge cases, the readings' parsers; both
  estimate rules; the estimate that replaces that of a job that has not
  started; the reservation; admission when it fits (equality included),
  when nothing runs, backfill, the 64-skip guard; caps and their values;
  a cap kill alone (fails) and beside others (one alone retry, then
  fails; once only); pressure (newest by start order, `2 ×` the sample,
  head of the queue, not with one job, alone after three, caps first);
  `B = 0`; `finished` with retry and `stopping`.
- `crates/slip_exec/tests/pool.rs` — §5–§7 with `slip-fake-worker` under a
  fake sampler (real `/proc` values, or a constant): every row of §5.4
  (`ok`, `diagnosed`, `fail:`, `panic`, `exit:`, `abort`, `garbage`,
  `wrong-observer`, `no-shard`, `hang` with a 3 s timeout, `late-output`)
  with the retry, the two records, messages and logs; a `Ready` for another
  protocol, a silent exit, a missing program; `-j` and the implicit token
  against a test fifo (all tokens back, after failures too); plan order;
  `worker_jobs = 3`; cap alone, cap retry alone, pressure, `B = 0`, rule 1
  of the estimate across two runs, the address-space cap and `env_remove`
  seen in `/proc`; the workers' `tmp/` entries removed after a crash, a
  protocol violation, a timeout, a cap kill and a pressure kill
  (`s2_cleaning_*`); `SIGINT` and `SIGTERM` to a re-executed probe running
  the pool (dies by the signal, workers gone, fifo whole, lock and `tmp/`
  clean, a run record of six `cancelled` jobs, no logs left); a `verify`
  that learns, or has too few jobs to (`s6_verify_*`). Every run is
  bounded (2 min) and checks that the record validates, accounts for every
  attempt and that the outcomes match the shards (`check_run`).
- `crates/slip_exec/src/bin/slip-fake-worker.rs` — the test fixture behind
  `worker.rs` and `pool.rs`, not part of Slip: `serve` with tool
  `slip-fake-worker`, `--jobs <n>` (default 1), `--stack <bytes>` (default
  16 MiB) and `--scratch 0|1`. Its behaviours (`observer.command.argv[1]`)
  are documented at the top of the file; `abort` sends itself `SIGKILL`
  (through `kill`, so no core file is written); `garbage`,
  `wrong-observer` and `no-shard` exit 0 right after writing. With
  `--scratch 1`, each job first makes `tmp/<pid>.d/f` and a loose file
  `tmp/<pid>.fake.tmp`, names both on standard error, and removes the
  loose file only if the behaviour returns.
- `crates/slip_cli/tests/args.rs` — §8: the command line, parsed without
  starting a process; the options of `verify`, `declare`, `units` and of
  the worker, unpaired `--root` and `--post`.
- `crates/slip_cli/tests/cli.rs` — §8 through the executable, including
  each exit status of §8.5, and §8.10: the files written, a replaced
  file, an error naming its path.
- `crates/slip_exec/tests/store.rs` — also §2 `declared/`: publishing a
  valid and an invalid `DECL`, the name by content id, reading, a store
  initialised without the directory.
- `crates/slip_cli/tests/verify.rs` — §8.7 to §8.9 through the
  executable (`spec/verify.md` "Tests"): every input error of §8.7, the
  `post` of a job as a worker sees it, statuses 0, 1 and 4, a shard of another
  run not read as this run's, `declare` with each error of
  `spec/verify.md` §2.3 and its output, `units` with and without
  `--post-image` and `--match`.
- `crates/slip_cli/tests/image.rs`, `crates/slip_cli/tests/verify_job.rs`,
  `crates/slip_cli/tests/locate.rs`, `crates/slip_cli/tests/declare.rs` —
  `spec/verify.md` "Tests".
- `crates/slip_exec/tests/worker.rs` — §5.2, protocol 2: `Job` with
  neither field, with `transform`, with `post` of each image form; a
  `PostImage` tag that is not known; root maps out of order; a `Ready`
  of protocol 1 refused by the coordinator.
- `crates/slip_exec/tests/worker.rs`, `crates/slip_exec/tests/pool.rs`
  — §5.2, protocol 5, and §5.6. Hand-written tag 4 bytes, malformed and
  truncated completions, per-attempt measurements across worker reuse,
  missing measurements, failures and retries.
- §8.11 to §8.14 — `spec/edits.md` "Tests".

## Open questions

- A verify job's first estimate is rule 2 of §6, not the observer's peak
  in the map phase: rule 1 reads records of the same phase only. Reading
  the latest map record for a verify job that has no verify record is a
  small change to `admission`, proposed in `spec/verify.md`.
- `--findings` and `--locate` still travel on the worker's command line
  (§8.4), and no shard records them. A report states them
  (`spec/verify.md` §7.1); a shard read without its report does not say
  how many findings it was cut to, except by `total` against the length
  of `findings`.
- `pool::run_with` gives every job of a run the same `transform` and
  `post` (§5.7). Jobs of different rounds in one pool run (repair, M4)
  need them per observer.
- `declare` and `units` parse in the calling process (§8.8), outside the
  pool: no admission, no cap, no retry, one observer at a time. Enough
  for a handful of observers; a relocation whose names no small selection
  sees needs them run as a phase.
- Defaults of `--estimate-base` and `--estimate-per-byte` are guesses until
  M0 measures LLVM; so is `--worker-jobs 1`, which costs a process start and
  later a transform compilation per observer.
- Cache keys for shards (command, input digests, transform, tool version)
  replace the plan-id directory in M5.
- The wrapper of §4 applies the address-space cap after the child has
  started, so a child runs for a moment without it, and a sample taken
  then reads its limit as unlimited.
- Dropping a `Child` that was not reaped waits for it without a bound after
  `SIGKILL`; a child stuck in the kernel would hang its owner.
- Killing a process group starts a `kill` process, since std has no safe
  `kill(2)`. One process start per kill is acceptable at Slip's rates.
- A stale lock whose process id has been reused by an unrelated process
  reads as busy until the file is removed by hand.
- `parse` prints nothing while it runs. A progress line (observers done,
  running, memory reserved) belongs on standard error when it is a terminal;
  the pool needs a way to report it.
- Removal of a worker's `tmp/` entries (§2 "Cleaning") is best effort in
  three places: the signal path's own removal, for a run that misses its
  wait, has no test that isolates it; a worker whose stream thread fails
  to start is dropped without removal; a worker killed and not yet reaped
  when the run is abandoned can write one more entry after the removal.
  The next exclusive open removes what is left.
- Store corner cases: two openers initialising one empty directory at the
  same moment (one can be refused as unrecognised); entries under `tmp/`
  that the store did not name are never removed; without `/proc` nothing
  is ever stale; a worker given a store that has been removed creates a
  new one; two `Store`s of one process share a scratch directory.
- `jobserver::resolve_pool_size` accepts `0` and a padded number for
  `$SLIP_JOBS`; `cargo xtask jobserver` refuses both itself
  (`spec/harness.md` §5). One rule, in `slip_exec`.
- Nothing is `fsync`ed. A crash of the machine can leave a published file
  empty; the container trailer makes that detectable, not impossible.
- Whether the coordinator should lower its budget when other processes in
  the same cgroup use memory. Today the budget is static.
- Coordinator corner cases: a store or I/O error while a job is being
  started or finished leaves that job out of the `cancelled` run record; a
  worker that has exited but whose attempt is not finished still counts
  towards pressure with its last sample, so a crash in that window can be
  recorded as a pressure requeue; a `Done` not delivered within 1 s of the
  worker being reaped is a crash; the estimate's rule 1 reads the most
  recent run record even when that run was cancelled; idle workers kept
  for reuse hold memory that admission does not count; while a worker is
  ending the loop polls every 5 ms.
- A panic of the front end is caught by Kiln's entry and returned to the
  parse task (`spec/model.md` §8.4), so the job answers `Failed` and the
  worker goes on serving: the next observer runs in the same process, and
  the coordinator retries the failed one once, although a front-end panic
  on a given unit is deterministic. Answering "do not retry, and end this
  worker" needs a field in the protocol's `Failed` (§5.2); until then a
  panic costs one retry and no fresh process.
- A job that must run alone blocks the jobs behind it instead of letting
  them start around it. Simple and never over budget; costs throughput when
  a large job waits for the running ones to drain.
