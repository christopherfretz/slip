//! The response files that a reader's command names (`spec/cdb.md` §4). They
//! are inputs of the reader (`spec/verify.md` §5.5), and no shard has them:
//! the plan keeps the words they gave.

use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
use std::path::Path;

use slip_cdb::database::{Defect, Entry};
use slip_model::hash::content_digest;
use slip_model::{Digest, Observer, Plan};

type Files = Result<Vec<Vec<u8>>, String>;

/// By observer, the response files of every entry it came from, or why they
/// are not known. Observers without one are left out. Read once a run, when
/// first asked for.
#[derive(Default)]
pub(crate) struct CommandFiles(OnceCell<BTreeMap<Digest, Files>>);

impl CommandFiles {
    pub fn of(&self, plan: &Plan, observer: &Digest) -> Option<&Files> {
        self.0.get_or_init(|| read(plan)).get(observer)
    }
}

fn read(plan: &Plan) -> BTreeMap<Digest, Files> {
    let databases: Vec<_> = plan.configurations.iter().map(|c| database(&c.database)).collect();
    let files = |o: &Observer| (o.id, files_of(o, &databases));
    let named = |(_, files): &(_, Files)| files.as_ref().is_ok_and(Vec::is_empty);
    plan.observers.iter().map(files).filter(|found| !named(found)).collect()
}

/// The entries of the database the plan was made from.
fn database(file: &slip_model::FileRef) -> Result<Vec<Result<Entry, Defect>>, String> {
    let path = Path::new(OsStr::from_bytes(&file.path));
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if content_digest(&bytes) != file.content {
        return Err(format!("{} is not the plan's any more", path.display()));
    }
    slip_cdb::database::read_json(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

fn files_of(o: &Observer, databases: &[Result<Vec<Result<Entry, Defect>>, String>]) -> Files {
    let mut out = Vec::new();
    for origin in &o.origins {
        let at = |i: u64| usize::try_from(i).ok();
        let entries = at(origin.configuration).and_then(|i| databases.get(i));
        let entries = entries.ok_or("no such configuration")?.as_ref().map_err(Clone::clone)?;
        let Some(Ok(entry)) = at(origin.entry).and_then(|i| entries.get(i)) else {
            return Err("no such entry in the database".to_owned());
        };
        let directory = Path::new(&entry.directory);
        let (_, files) =
            slip_cdb::rsp::expand_with_files(directory, &entry.arguments).map_err(|e| e.detail)?;
        out.extend(files.into_iter().map(|f| f.into_os_string().into_vec()));
    }
    Ok(out)
}
