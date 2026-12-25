//! `slip apply` (`spec/exec.md` §8.14, `spec/edits.md` §7.2, §7.3,
//! §10.2): the post-image of a published result written to the working
//! tree or as a patch, and `--recover`.
//!
//! Whether a result may be written is `slip_verify::conclude::permits`'s
//! answer, asked first; the ownership the write checks is the request's
//! (`TRFM`, found through the result), never the command line's.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use slip_apply::{ApplyError, Recovered, Refused, WriteError};
use slip_exec::signals;
use slip_exec::store::{self as exec_store, Object, Store};
use slip_model::editset::EditSet;
use slip_model::overlay::Overlay;
use slip_model::result::{State, TransformResult};
use slip_model::transform::{Ownership, Transform};
use slip_model::{Digest, Plan};
use slip_verify::conclude::{Allow, permits};
use slip_verify::run::world::World;

use super::store::{DiskFiles, StoreBlobs, StoreJournal, lossy, selected_of_round};
use super::{CommandError, failure, read_checked};
use crate::args::{self, ApplyAction, ApplyArgs, DEFAULT_STORE};
use crate::commands::{self, Failure, store_failure};
use crate::status;

/// What `apply_result` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Applied {
    /// `--write`: this many files replaced (an entry whose `post` is its
    /// `pre` is not one).
    Written(u64),
    /// `--patch`: the patch is at this path, as given.
    Patch(PathBuf),
    /// `permits` said no: nothing was read beyond the result and its set,
    /// nothing written. The result's state.
    NotPermitted(State),
    /// The write was refused (§7.3 step 1 or 4, or the re-check before a
    /// rename): the tree is as it was. Or the patch was (a path `--write`
    /// would refuse by its ownership or spelling, or a stale file): no
    /// patch was written.
    Refused(Refused),
}

/// The name of a refusal (§7.3) and the path it names.
pub fn refused_name(r: &Refused) -> (&'static str, &[u8]) {
    match r {
        Refused::NotOwned(p) => ("not_owned", p),
        Refused::HardLinked(p) => ("hard_linked", p),
        Refused::NotWritable(p) => ("not_writable", p),
        Refused::StaleFile(p) => ("stale_file", p),
        Refused::NotRegular(p) => ("not_regular", p),
        Refused::StagedExists(p) => ("staged_exists", p),
        Refused::ReadOnly(p) => ("read_only", p),
        Refused::OwnerChanged(p) => ("owner_changed", p),
        Refused::JournalNotOwned(p) => ("journal_not_owned", p),
        Refused::NotCanonical { path, .. } => ("not_canonical", path),
    }
}

/// The text after `refused <name>: ` of a refusal: its path, and for
/// `not_canonical` the spelling on disk.
pub(crate) fn refused_detail(r: &Refused) -> Vec<u8> {
    let (_, path) = refused_name(r);
    let mut line = path.to_vec();
    if let Refused::NotCanonical { on_disk, .. } = r {
        line.extend_from_slice(b" is not spelled as on disk");
        if let Some(d) = on_disk {
            line.extend_from_slice(b" (");
            line.extend_from_slice(d);
            line.push(b')');
        }
    }
    line
}

/// A result and its edit set, read and checked against their ids.
pub(crate) fn load_result(
    store: &Store,
    result_id: Digest,
) -> Result<(TransformResult, EditSet), CommandError> {
    let result =
        read_checked(store, Object::Result, &result_id, "the result", TransformResult::from_bytes)?;
    let set =
        read_checked(store, Object::EditSet, &result.edits, "the edit set", EditSet::from_bytes)?;
    Ok((result, set))
}

/// The overlay `id`, checked against its id and against the edit set it
/// must be of.
fn load_overlay(store: &Store, id: Digest, edits: Digest) -> Result<Overlay, CommandError> {
    let overlay = read_checked(store, Object::Overlay, &id, "the overlay", Overlay::from_bytes)?;
    if overlay.edits != edits {
        return Err(CommandError::Input(format!(
            "{}: the overlay is of edit set {}, not of the result's, {edits}",
            store.object_path(Object::Overlay, &id).display(),
            overlay.edits
        )));
    }
    Ok(overlay)
}

/// The ownership of request `id` (§2.1), its entries checked to exist
/// and be spelled on disk ([`super::read_request`]) before anything is
/// checked against it or written.
fn ownership_of(store: &Store, id: Digest) -> Result<Ownership, CommandError> {
    Ok(super::read_request(store, &id)?.ownership)
}

/// §7.2 or §7.3 for the published result `result_id`, once
/// `slip_verify::conclude::permits` has said yes for `allow`. The
/// ownership both actions check is the request's (`result.transform`,
/// which `permits` checked is the set's), and the overlay must be the
/// result's and of its set. `--patch` refuses what `--write` refuses by
/// path (`slip_apply::check_owned`: not owned, not spelled as on disk)
/// and a stale file. Writes `written <n> file(s)` or `patch <path>` to
/// `out` when done.
///
/// `Input` errors: anything missing from the store or not the file its id
/// names; for `--write`, a failed operation (with the journal named when
/// one is left) or a journal already there; for `--patch`, a name a patch
/// cannot carry, or a patch that cannot be written. `Usage` for `--patch`
/// with an overlay file outside `relative_to`.
pub fn apply_result(
    store: &Store,
    result_id: Digest,
    action: &ApplyAction,
    relative_to: Option<&Path>,
    allow: Allow,
    out: &mut dyn Write,
) -> Result<Applied, CommandError> {
    let (result, set) = load_result(store, result_id)?;
    if !permits(&result, &set, allow) {
        return Ok(Applied::NotPermitted(result.state));
    }
    let Some(overlay_id) = result.overlay else {
        unreachable!("permits says yes only to a result of a state that has an overlay")
    };
    let overlay = load_overlay(store, overlay_id, result.edits)?;
    let ownership = ownership_of(store, result.transform)?;
    match action {
        ApplyAction::Write => {
            let written = slip_apply::write(
                &overlay,
                overlay_id,
                &ownership,
                &slip_apply::fs::DiskTree,
                &StoreBlobs(store),
                &StoreJournal(store),
            );
            match written {
                Ok(n) => {
                    let _ = writeln!(out, "written {n} file(s)");
                    Ok(Applied::Written(n))
                }
                Err(WriteError::Refused(r)) => Ok(Applied::Refused(r)),
                Err(e) => Err(write_error(store, e)),
            }
        }
        ApplyAction::Patch(file) => {
            match slip_apply::check_owned(&overlay, &ownership, &slip_apply::fs::DiskTree) {
                Ok(()) => {}
                Err(WriteError::Refused(r)) => return Ok(Applied::Refused(r)),
                Err(e) => return Err(write_error(store, e)),
            }
            if let Some(r) = write_patch(store, &overlay, file, relative_to)? {
                return Ok(Applied::Refused(r));
            }
            let _ = out.write_all(b"patch ");
            let _ = out.write_all(&args::os_bytes(file.as_os_str()));
            let _ = writeln!(out);
            Ok(Applied::Patch(file.clone()))
        }
        ApplyAction::Recover => {
            Err(CommandError::Usage("`--recover` is not an action on a result".to_owned()))
        }
    }
}

/// The first line of a candidate patch (`spec/edits.md` §8.6), and the
/// words that end the line `candidate patch <file>: …`: whether the
/// result `result_id` is accepted, and its state. A candidate of a result
/// that is not accepted says so: it is the edit set for the build and the
/// tests to judge, never an accepted patch.
pub fn candidate_header(result_id: Digest, state: State) -> (String, String) {
    let words = if accepted(state) {
        format!("accepted (state {})", state.name())
    } else {
        format!("NOT accepted (state {}); the build and the tests judge it", state.name())
    };
    (format!("# slip candidate patch of result {result_id}: {words}\n"), words)
}

/// Whether a result in `state` is accepted (`spec/verify.md` §7.4): its
/// edit set passed verify, strictly or by outcome, with or without residue.
fn accepted(state: State) -> bool {
    matches!(state, State::Verified | State::VerifiedWithResidue | State::VerifiedByOutcome)
}

/// `--candidate-patch <file>` of `rename` and `check` (`spec/edits.md`
/// §8.6): the patch of result `result_id`'s overlay whatever its state,
/// its first line [`candidate_header`]'s, refused only as `--patch`
/// refuses a file (not owned, not spelled as on disk, stale, outside
/// `relative_to`). Prints `candidate patch <file>: <words>` to `out`, or
/// why none was written to `err`. Changes no state, publishes nothing and
/// returns nothing: the command's status is the result's.
pub fn write_candidate(
    store: &Store,
    result_id: Digest,
    file: &Path,
    relative_to: Option<&Path>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) {
    let not_written = |err: &mut dyn Write, why: &str| {
        let _ = writeln!(err, "slip: --candidate-patch {}: {why}; not written", file.display());
    };
    let written = (|| -> Result<Result<String, String>, CommandError> {
        let (result, _) = load_result(store, result_id)?;
        let Some(overlay_id) = result.overlay else {
            return Ok(Err(format!("the result is {}: it has no overlay", result.state.name())));
        };
        let overlay = load_overlay(store, overlay_id, result.edits)?;
        let ownership = ownership_of(store, result.transform)?;
        let refused = match slip_apply::check_owned(&overlay, &ownership, &slip_apply::fs::DiskTree)
        {
            Ok(()) => None,
            Err(WriteError::Refused(r)) => Some(r),
            Err(e) => return Err(write_error(store, e)),
        };
        let (header, words) = candidate_header(result_id, result.state);
        let refused = match refused {
            Some(r) => Some(r),
            None => write_patch_with(store, &overlay, file, relative_to, header.as_bytes())?,
        };
        Ok(match refused {
            Some(r) => {
                let (name, _) = refused_name(&r);
                Err(format!("refused {name}: {}", lossy(&refused_detail(&r))))
            }
            None => Ok(words),
        })
    })();
    match written {
        Ok(Ok(words)) => {
            let _ = out.write_all(b"candidate patch ");
            let _ = out.write_all(&args::os_bytes(file.as_os_str()));
            let _ = writeln!(out, ": {words}");
        }
        Ok(Err(why)) => not_written(err, &why),
        Err(e) => not_written(err, &e.to_string()),
    }
}

/// An error of `write` or `recover` other than a refusal, as an input
/// error (status 3).
fn write_error(store: &Store, e: WriteError) -> CommandError {
    match e {
        WriteError::Io { path, message, journal_left } => {
            let journal = if journal_left {
                format!(
                    "; the store keeps the journal ({}): run `slip apply --recover`",
                    store.journal_path().display()
                )
            } else {
                String::new()
            };
            CommandError::Input(format!("{}: {message}{journal}", lossy(&path)))
        }
        WriteError::Journal(m) => {
            CommandError::Input(format!("{}: {m}", store.journal_path().display()))
        }
        WriteError::Invalid(m) => CommandError::Input(format!("apply: {m}")),
        WriteError::Refused(r) => {
            let (name, _) = refused_name(&r);
            CommandError::Input(format!("refused {name}: {}", lossy(&refused_detail(&r))))
        }
    }
}

/// The temporary of the patch being written, which the signal path
/// removes (SIGINT, SIGTERM) with the store's `tmp/` entries.
static PATCH_TMP: Mutex<Option<PathBuf>> = Mutex::new(None);

/// The signal path's part for the patch: removes its temporary, if one is
/// being written. Never blocks on the lock (the main thread holds it only
/// to set or clear the name).
pub(crate) fn remove_patch_tmp() {
    if let Ok(mut slot) = PATCH_TMP.try_lock()
        && let Some(p) = slot.take()
    {
        let _ = fs::remove_file(p);
    }
}

fn set_patch_tmp(p: Option<PathBuf>) {
    if let Ok(mut slot) = PATCH_TMP.lock() {
        *slot = p;
    }
}

/// The name of the temporary of a patch to `file` by process `pid`:
/// `.<name>.slip-tmp.<pid>` beside it.
fn patch_tmp(file: &Path, pid: u32) -> Option<PathBuf> {
    let mut tmp_name = std::ffi::OsString::from(".");
    tmp_name.push(file.file_name()?);
    tmp_name.push(format!(".slip-tmp.{pid}"));
    Some(file.with_file_name(tmp_name))
}

/// The temporaries of patches to `file` that another process left beside
/// it (killed by SIGKILL, or still running): reported by the command, not
/// removed (whether their process is alive cannot be told portably).
pub(crate) fn patch_leftovers(file: &Path) -> Vec<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    // test-scratch: one case owner: the CLI test supplies a private output tree.
    let (Some(name), Some(mine)) = (file.file_name(), patch_tmp(file, std::process::id())) else {
        return Vec::new();
    };
    let mut prefix = b".".to_vec();
    prefix.extend_from_slice(name.as_bytes());
    prefix.extend_from_slice(b".slip-tmp.");
    let dir = match file.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    };
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    let mut found: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.file_name())
        .filter(|n| {
            n.as_bytes()
                .strip_prefix(prefix.as_slice())
                .is_some_and(|pid| !pid.is_empty() && pid.iter().all(u8::is_ascii_digit))
        })
        .map(|n| file.with_file_name(n))
        .filter(|p| *p != mine)
        .collect();
    found.sort();
    found
}

/// §7.2: the patch written to a temporary file beside `file` and renamed
/// to it, so that `file` is the whole patch or is left as it was. `Some`:
/// a file is not the pre-image (`stale_file`), and no patch was written.
pub(crate) fn write_patch(
    store: &Store,
    overlay: &Overlay,
    file: &Path,
    relative_to: Option<&Path>,
) -> Result<Option<Refused>, CommandError> {
    write_patch_with(store, overlay, file, relative_to, b"")
}

/// [`write_patch`] with `header` written first (§8.6: a candidate's line).
fn write_patch_with(
    store: &Store,
    overlay: &Overlay,
    file: &Path,
    relative_to: Option<&Path>,
    header: &[u8],
) -> Result<Option<Refused>, CommandError> {
    use std::os::unix::ffi::OsStrExt;
    let dir = match relative_to {
        None => None,
        Some(d) => Some(
            // The real path spelled as on disk (`spec/edits.md` §2.1), as
            // the overlay's paths are.
            slip_spelling::real_path(d)
                .map_err(|e| CommandError::Input(format!("{}: {}", d.display(), e.detail())))?,
        ),
    };
    let dir_bytes = dir.as_ref().map(|d| d.as_os_str().as_bytes().to_vec());
    if let Some(d) = &dir_bytes {
        // §7.2: an overlay file outside the directory is a usage error.
        if let Some(f) = overlay.files.iter().find(|f| f.pre != f.post && !inside(&f.path, d)) {
            return Err(CommandError::Usage(format!(
                "{}: the file is not inside `--relative-to` {}",
                lossy(&f.path),
                lossy(d)
            )));
        }
    }
    // test-scratch: one case owner: the CLI test supplies a private output tree.
    let tmp = patch_tmp(file, std::process::id()).ok_or_else(|| {
        CommandError::Usage(format!("`--patch`: `{}` is not a file name", file.display()))
    })?;
    let io_failure = |p: &Path, e: &io::Error| CommandError::Input(format!("{}: {e}", p.display()));
    // Named for the signal path before it exists: a signal between the
    // create and the set would otherwise leave it.
    set_patch_tmp(Some(tmp.clone()));
    let created = fs::OpenOptions::new().write(true).create_new(true).open(&tmp);
    let handle = match created {
        Ok(h) => h,
        Err(e) => {
            // Not ours (`AlreadyExists`), or not made: not to be removed.
            set_patch_tmp(None);
            return Err(io_failure(&tmp, &e));
        }
    };
    let mut sink = io::BufWriter::new(handle);
    if let Err(e) = sink.write_all(header) {
        drop(sink);
        let _ = fs::remove_file(&tmp);
        set_patch_tmp(None);
        return Err(io_failure(&tmp, &e));
    }
    let blobs =
        |id: Digest| -> io::Result<Vec<u8>> { slip_apply::Blobs::get(&StoreBlobs(store), id) };
    let made = slip_apply::patch(overlay, &DiskFiles, &blobs, dir_bytes.as_deref(), &mut sink);
    let finished = match made {
        Err(ApplyError::StaleFile(p)) => Ok(Some(Refused::StaleFile(p))),
        Err(e) => Err(patch_error(e)),
        Ok(()) => (|| {
            let handle = sink.into_inner().map_err(|e| io_failure(&tmp, e.error()))?;
            handle.sync_all().map_err(|e| io_failure(&tmp, &e))?;
            fs::rename(&tmp, file).map_err(|e| io_failure(file, &e))?;
            Ok(None)
        })(),
    };
    if !matches!(finished, Ok(None)) {
        let _ = fs::remove_file(&tmp);
    }
    set_patch_tmp(None);
    finished
}

fn inside(path: &[u8], dir: &[u8]) -> bool {
    dir == b"/" || matches!(path.strip_prefix(dir), Some([b'/', rest @ ..]) if !rest.is_empty())
}

/// An error of `slip_apply::patch` other than a stale file (a refusal,
/// `write_patch`) as an input error (status 3).
fn patch_error(e: ApplyError) -> CommandError {
    match e {
        ApplyError::StaleFile(p) => CommandError::Input(format!(
            "{}: stale_file: the file is not the pre-image the result was made from",
            lossy(&p)
        )),
        ApplyError::TooLarge(p) => CommandError::Input(format!("{}: too_large", lossy(&p))),
        ApplyError::NotAccepted => CommandError::Input("apply: the edit set is refused".to_owned()),
        ApplyError::Invalid(m) => CommandError::Input(format!("apply: {m}")),
        ApplyError::Io(p, m) => CommandError::Input(format!("{}: {m}", lossy(&p))),
    }
}

/// `slip apply` (§10.2, §10.5).
pub(crate) fn main(
    a: &ApplyArgs,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> commands::Result<u8> {
    let dir = a.store.clone().unwrap_or_else(|| PathBuf::from(DEFAULT_STORE));
    if a.action == ApplyAction::Recover {
        return recover(&dir, out, err);
    }
    let Some(prefix) = &a.result else {
        return Err(Failure::Usage("`apply` needs `--result` or `--recover`".to_owned()));
    };
    // Exclusive: a store with a journal is refused (`StoreError::UnfinishedWrite`).
    let store = commands::open_store(&dir, exec_store::Access::Exclusive)?;
    let clean_store = exec_store::cleanup_on_signal(&store);
    signals::install(Box::new(move || {
        remove_patch_tmp();
        clean_store();
    }));
    if let ApplyAction::Patch(file) = &a.action {
        for p in patch_leftovers(file) {
            let _ = writeln!(
                err,
                "slip: {}: the temporary of a patch by another run (killed, or still running); \
                 not removed",
                p.display()
            );
        }
    }
    let result_id = find_result(&store, prefix)?;
    let (result, _) = load_result(&store, result_id).map_err(failure)?;
    let _ = writeln!(out, "result {result_id}");
    let _ = writeln!(out, "state {}", result.state.name());
    let plan = plan_of(&store, &result);
    match world_of(&store, &result, plan.as_ref()) {
        Some(world) => {
            let _ = write!(out, "{}", world.lines());
        }
        None => {
            let _ = writeln!(
                out,
                "world: not known; the store no longer has the run's plan or its selection"
            );
        }
    }
    limit_lines(plan.as_ref(), &result, out);
    let allow =
        Allow { residue: a.allow_residue, errors: a.allow_errors, partial: a.allow_partial };
    let applied = apply_result(&store, result_id, &a.action, a.relative_to.as_deref(), allow, out)
        .map_err(failure)?;
    let asked = if a.action == ApplyAction::Write { "--write" } else { "--patch" };
    // §10.5: the status says what apply did, not the result's verdict: 0
    // when what was asked was done (whatever state the options permitted),
    // 1 when it was refused and nothing was written.
    match applied {
        Applied::Written(_) | Applied::Patch(_) => Ok(status::OK),
        Applied::NotPermitted(state) => {
            let pending = if state == State::NotVerified {
                ownership_pending_count(&store, &result)
            } else {
                0
            };
            let _ = writeln!(
                err,
                "{}",
                super::report::not_permitted_message(
                    result_id, state, asked, &result, None, pending, allow,
                )
            );
            Ok(status::FINDINGS)
        }
        Applied::Refused(r) => {
            let (name, _) = refused_name(&r);
            let _ = write!(err, "slip: refused {name}: ");
            let _ = err.write_all(&refused_detail(&r));
            let _ = writeln!(err, "; nothing was written");
            Ok(status::FINDINGS)
        }
    }
}

/// The result's plan, when it is in the store.
fn plan_of(store: &Store, result: &TransformResult) -> Option<Plan> {
    let bytes = store.read_plan(&result.plan).ok().flatten()?;
    Plan::from_bytes(&bytes).ok()
}

/// The world the stored result answers for (`spec/migrate.md` §1.1): of its
/// plan and the observers its round selected. `None` when the store no longer
/// has both.
fn world_of(store: &Store, result: &TransformResult, plan: Option<&Plan>) -> Option<World> {
    let plan = plan?;
    let selected = selected_of_round(store, result.plan, plan, result.round).ok()?;
    Some(World::of(plan, selected.into_iter().map(|i| plan.observers[i].id)))
}

/// The `limit` lines of the stored result (`spec/verify.md` §9.4,
/// `spec/edits.md` §10.5; WP-290), one per limit in the result's order,
/// each naming the observer's main file when the result's plan is in the
/// store (its id otherwise): `apply` has no report, and the result is
/// where the limits are kept.
fn limit_lines(plan: Option<&Plan>, result: &TransformResult, out: &mut dyn Write) {
    for l in &result.limits {
        let main = plan
            .and_then(|p| p.observers.iter().find(|o| o.id == l.observer))
            .map_or_else(|| l.observer.to_string().into_bytes(), |o| o.main.path.clone());
        let _ = writeln!(out, "{}", slip_verify::run::open_configuration_line(&l.pending, &main));
    }
}

/// Counts observers whose accepted `ok` verify shard for `result`'s
/// `(plan, round, declared, overlay)` carries section 44 (`ownership_pending`),
/// so `slip apply` names `ownership pending <n>` on stderr as `slip rename`
/// does (WP-180 N-F4).
///
/// Zero when the result's declaration has no namespace rule: section 44 is
/// then the limit `open_configuration`, never a cause (`spec/verify.md`
/// §9.3, WP-290), and the decision is the declaration's
/// (`slip_verify::run::ownership_pending_blocks`), as for the report. A
/// declaration the store cannot give is read as one with the rule: the
/// count names causes only, never decides.
fn ownership_pending_count(store: &Store, result: &TransformResult) -> usize {
    let Some(declared) = result.declared else { return 0 };
    let blocks = store
        .read_declared(&declared)
        .ok()
        .flatten()
        .and_then(|b| slip_model::declared::Declared::from_bytes(&b).ok())
        .is_none_or(|d| slip_verify::run::ownership_pending_blocks(&d));
    if !blocks {
        return 0;
    }
    let Ok(Some(run_bytes)) =
        store.latest_run_of_round(&result.plan, slip_model::Phase::Verify, result.round)
    else {
        return 0;
    };
    let Ok(run) = slip_model::RunRecord::from_bytes(&run_bytes) else { return 0 };
    let last = crate::verify_cmd::last_shards(&run);
    let want = slip_model::Binding { declared, overlay: result.overlay, pre: result.round };
    let mut pending = 0usize;
    for (observer, expected_id) in last {
        let Some(expected_id) = expected_id else { continue };
        let Ok(Some(bytes)) =
            store.read_shard(&result.plan, slip_model::Phase::Verify, result.round, &observer)
        else {
            continue;
        };
        if slip_model::formats::content_id(&bytes).ok() != Some(expected_id) {
            continue;
        }
        let Ok(shard) = slip_model::Shard::from_bytes(&bytes) else { continue };
        if shard.phase == slip_model::Phase::Verify
            && shard.validate().is_ok()
            && shard.outcome.status == slip_model::Status::Ok
            && shard.binding.as_ref() == Some(&want)
            && shard.ownership_pending.is_some()
        {
            pending += 1;
        }
    }
    pending
}

/// The one result whose id starts with `prefix` (4 to 64 lower-case
/// hexadecimal digits), as `--plan` finds a plan (§8.5).
fn find_result(store: &Store, prefix: &str) -> commands::Result<Digest> {
    let ids =
        store.find_object(Object::Result, prefix).map_err(|e| store_failure(store.root(), &e))?;
    match ids.as_slice() {
        [id] => Ok(*id),
        [] => Err(Failure::Input(format!(
            "result {prefix}: no result in the store {} has an id starting with it",
            store.root().display()
        ))),
        several => {
            let names: Vec<String> = several.iter().map(ToString::to_string).collect();
            Err(Failure::Input(format!(
                "result {prefix}: {} results have an id starting with it: {}",
                several.len(),
                names.join(", ")
            )))
        }
    }
}

/// The ownership of the write a journal records: the overlay it names, its
/// edit set, the set's request. Each link is a content id, and the write
/// was given that request's ownership (`apply_result` checked that the
/// overlay is the result's and of its set, and `permits` that the result's
/// request is the set's), so this is the ownership of the run that wrote
/// the journal (`spec/landed/edits/WP-063.md` §7). And the journal must be
/// exactly the one a write of that overlay publishes
/// (`slip_apply::journal::Journal::of_write`: the same files, `pre`,
/// `post` and staged names): a journal naming a file its overlay does not
/// change would have `recover` write a blob the write never replaced.
///
/// `Err(Ok(m))`: the journal is not its overlay's, or an entry of the
/// request's ownership does not exist or is not spelled on disk (the line
/// says what ends it); `Err(Err(e))`: a link cannot be read.
fn ownership_of_journal(
    store: &Store,
    j: &slip_apply::journal::Journal,
) -> Result<Ownership, Result<String, CommandError>> {
    let overlay = read_checked(
        store,
        Object::Overlay,
        &j.overlay,
        "the journal's overlay",
        Overlay::from_bytes,
    )
    .map_err(Err)?;
    if slip_apply::journal::Journal::of_write(&overlay, j.overlay) != *j {
        return Err(Ok(format!(
            "{}: the journal is not the one a write of its overlay {} makes (other files, \
             images or staged names); nothing was changed, the journal is kept",
            store.journal_path().display(),
            j.overlay
        )));
    }
    let set = read_checked(
        store,
        Object::EditSet,
        &overlay.edits,
        "the overlay's edit set",
        EditSet::from_bytes,
    )
    .map_err(Err)?;
    // The request read and its entries checked apart, so that an entry
    // refused (`spec/edits.md` §2.1) is told from a request not found:
    // the first ends when the entry is there again (§7.3).
    let id = set.transform;
    let t = read_checked(store, Object::Transform, &id, "the request", Transform::from_bytes)
        .map_err(Err)?;
    commands::entries_on_disk(&t.ownership).map_err(|e| {
        Ok(format!(
            "{}: {e}; nothing was changed, the journal is kept: --recover decides by the \
             write's request, which refuses this entry. Make the entry exist again, spelled as \
             the request records it, then run `slip apply --recover` again (spec/edits.md §7.3)",
            store.object_path(Object::Transform, &id).display()
        ))
    })?;
    Ok(t.ownership)
}

/// What `--recover` says of a journal cut short (§7.3 step 2).
fn interrupted_line(why: &str) -> String {
    format!(
        "recovered: the write was interrupted before any file was touched ({why}); the journal is \
         removed"
    )
}

/// `slip apply --recover` (§7.3): status 0 when the tree is the
/// pre-image again (or there was no journal), 3 when a file had to be
/// reported (the journal is kept) or recovery could not start.
fn recover(dir: &Path, out: &mut dyn Write, err: &mut dyn Write) -> commands::Result<u8> {
    let store = Store::open_for_recovery(dir).map_err(|e| store_failure(dir, &e))?;
    signals::install(Box::new(exec_store::cleanup_on_signal(&store)));
    let journal = StoreJournal(&store);
    let bytes = slip_apply::JournalStore::read(&journal)
        .map_err(|e| Failure::Input(format!("{}: {e}", store.journal_path().display())))?;
    let Some(bytes) = bytes else {
        let _ = writeln!(out, "recovered: no unfinished write");
        return Ok(status::OK);
    };
    let read = slip_apply::journal::Journal::read(&bytes).map_err(|m| {
        Failure::Input(format!(
            "{}: {m}; the journal is damaged, not cut short: it is kept and nothing was changed \
             (spec/edits.md §10.4)",
            store.journal_path().display()
        ))
    })?;
    let j = match read {
        slip_apply::journal::Read::Whole(j) => j,
        slip_apply::journal::Read::Interrupted(_) => {
            // Cut short before its publish returned: no file was touched
            // (§7.3 step 2). Read again by `discard_interrupted`, which
            // removes it only if it is still interrupted.
            match slip_apply::discard_interrupted(&journal) {
                Ok(Some(why)) => {
                    let _ = writeln!(out, "{}", interrupted_line(&why));
                    return Ok(status::OK);
                }
                Ok(None) => {
                    return Err(Failure::Input(format!(
                        "{}: the journal changed while it was read; run --recover again",
                        store.journal_path().display()
                    )));
                }
                Err(e) => return Err(failure(write_error(&store, e))),
            }
        }
    };
    let ownership = ownership_of_journal(&store, &j).map_err(|e| match e {
        Ok(m) => Failure::Input(m),
        Err(CommandError::Input(m)) => Failure::Input(format!(
            "{m}; the ownership of the unfinished write cannot be found, the journal is kept"
        )),
        Err(e) => failure(e),
    })?;
    let recovered =
        slip_apply::recover(&ownership, &slip_apply::fs::DiskTree, &StoreBlobs(&store), &journal);
    let r = match recovered {
        Ok(Some(Recovered { interrupted: Some(why), .. })) => {
            // Not reached: the journal read above was whole.
            let _ = writeln!(out, "{}", interrupted_line(&why));
            return Ok(status::OK);
        }
        Ok(None) => {
            let _ = writeln!(out, "recovered: no unfinished write");
            return Ok(status::OK);
        }
        Ok(Some(r)) => r,
        Err(WriteError::Refused(Refused::JournalNotOwned(p))) => {
            return Err(Failure::Input(format!(
                "{}: refused: journal_not_owned: the journal names a file the write's request \
                 does not own; nothing was changed, the journal is kept",
                lossy(&p)
            )));
        }
        Err(WriteError::Refused(r @ Refused::NotCanonical { .. })) => {
            return Err(Failure::Input(format!(
                "refused not_canonical: {}: the journal names a path not spelled as on disk; \
                 nothing was changed, the journal is kept",
                lossy(&refused_detail(&r))
            )));
        }
        Err(e) => return Err(failure(write_error(&store, e))),
    };
    let _ = writeln!(
        out,
        "recovered: restored {}, left {}, reported {}",
        r.restored.len(),
        r.left.len(),
        r.reported.len()
    );
    for p in &r.reported {
        let _ = write!(err, "slip: ");
        let _ = err.write_all(p);
        let _ = writeln!(
            err,
            ": neither the pre-image nor the post-image of the write; left as it is, the \
             journal is kept ({})",
            store.journal_path().display()
        );
    }
    Ok(if r.reported.is_empty() { status::OK } else { status::INPUT })
}
