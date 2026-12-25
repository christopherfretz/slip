//! What a verify job tells the walk of the skipped `#include`s of read-only
//! files (`spec/verify.md` §2.1 limit (iii); WP-242): whether the run
//! declares its closed world, and which owned files on disk a header name
//! the front end found no file for could mean.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use slip_digest::SkippedIncludePolicy;
use slip_model::transform::{FileClass, Ownership, covers};

use crate::image::Image;

/// The part of a verify job's parameters about skipped includes: one per
/// `Declared` and image, shared by the jobs a worker runs for them.
#[derive(Clone, Debug, Default)]
pub struct SkippedIncludes {
    /// The plan declares its closed world and lacks no compile of its
    /// databases, whichever observers this run selected.
    pub closed_world: bool,
    names: Arc<OnceLock<OwnedNames>>,
}

impl SkippedIncludes {
    /// Under the plan's own `closed_world` or not.
    pub fn new(closed_world: bool) -> SkippedIncludes {
        SkippedIncludes { closed_world, names: Arc::default() }
    }

    /// The owned file a missing header name could mean, for the walk of
    /// `image` under `files` ([`SkippedIncludePolicy::owned_named`]). The
    /// owned entries are listed when the first missing header asks.
    pub(crate) fn owned_named<'a>(
        &'a self,
        files: Option<&'a Ownership>,
        image: &'a Image,
    ) -> impl Fn(&str) -> Option<Vec<u8>> + Sync + 'a {
        move |header| {
            let files = files?;
            self.names.get_or_init(|| OwnedNames::list(files, image)).named(header)
        }
    }

    /// The policy with `owned_named` ([`Self::owned_named`]).
    pub(crate) fn policy<'a>(
        &self,
        owned_named: &'a (dyn Fn(&str) -> Option<Vec<u8>> + Sync),
    ) -> SkippedIncludePolicy<'a> {
        SkippedIncludePolicy { closed_world: self.closed_world, owned_named }
    }
}

/// Whether `plan` declares a closed world that holds for the verify walks:
/// no compile of its databases was left out of it.
pub(crate) fn declares_closed_world(plan: &slip_model::Plan) -> bool {
    plan.closed_world && left_out(plan).is_none()
}

/// Whether the closed world that `plan` declares holds for a run over `selected`
/// of its observers: none of its compiles is missing.
pub(crate) fn closed_world_holds(plan: &slip_model::Plan, selected: usize) -> bool {
    declares_closed_world(plan) && selected == plan.observers.len()
}

/// The first compile of its databases that `plan` left out.
fn left_out(plan: &slip_model::Plan) -> Option<&slip_model::Excluded> {
    plan.excluded.iter().find(|x| x.reason != slip_model::Reason::NotACompile)
}

/// Names in `report` the compile that keeps the plan's closed world from
/// holding.
pub(crate) fn tell_left_out(report: &mut slip_verify::run::Report, plan: &slip_model::Plan) {
    if let Some(x) = left_out(plan).filter(|_| plan.closed_world) {
        let colon = if x.detail.is_empty() { "" } else { ": " };
        let why = format!("{}{colon}{}", x.reason.name(), x.detail);
        report.closed_world_lacks(x.file.clone(), why);
    }
}

/// The owned and rebuilt files on disk, by their last path component.
#[derive(Debug, Default)]
struct OwnedNames {
    by_name: BTreeMap<Vec<u8>, BTreeSet<Vec<u8>>>,
    /// The first path that could not be read: what it holds is not known, so
    /// every missing header may name a file in it.
    unread: Option<Vec<u8>>,
}

impl OwnedNames {
    fn list(files: &Ownership, image: &Image) -> OwnedNames {
        let mut out = OwnedNames::default();
        for entry in files.owned.iter().chain(&files.rebuilt) {
            // The entry itself: the build may not have made it yet.
            out.add(entry.clone());
            out.walk(entry, files, image);
            for m in image.maps() {
                if covers(&m.subject, entry) {
                    let post = [&m.post[..], &entry[m.subject.len()..]].concat();
                    out.walk(&post, files, image);
                } else if covers(entry, &m.subject) {
                    out.walk(&m.post, files, image);
                }
            }
        }
        out
    }

    fn add(&mut self, path: Vec<u8>) {
        if let Some(name) = path.rsplit(|&b| b == b'/').next().filter(|n| !n.is_empty()) {
            self.by_name.entry(name.to_vec()).or_default().insert(path);
        }
    }

    /// Every file under `dir` the run owns or rebuilds, under its own name
    /// (a symbolic link to a file under the link's). `.git` holds no source;
    /// links to directories are not followed.
    fn walk(&mut self, path: &[u8], files: &Ownership, image: &Image) {
        let on_disk = Path::new(OsStr::from_bytes(path));
        let meta = match fs::symlink_metadata(on_disk) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Err(_) => {
                self.unread.get_or_insert_with(|| image.to_subject(path));
                return;
            }
        };
        if !meta.is_dir() {
            let subject = image.to_subject(path);
            let is_file =
                meta.is_file() || fs::metadata(on_disk).is_ok_and(|target| target.is_file());
            if is_file && files.class(&subject) != FileClass::ReadOnly {
                self.add(subject);
            }
            return;
        }
        if path.ends_with(b"/.git") {
            return;
        }
        let children = fs::read_dir(on_disk).and_then(Iterator::collect::<std::io::Result<Vec<_>>>);
        let Ok(children) = children else {
            self.unread.get_or_insert_with(|| image.to_subject(path));
            return;
        };
        for child in children {
            self.walk(child.path().as_os_str().as_bytes(), files, image);
        }
    }

    /// The least owned file whose path ends with the components of `header`.
    fn named(&self, header: &str) -> Option<Vec<u8>> {
        let wanted = components(header)?;
        let hit = self.by_name.get(wanted.last()?.as_bytes()).and_then(|paths| {
            paths.iter().find(|p| {
                let mut have = p.rsplit(|&b| b == b'/');
                wanted.iter().rev().all(|w| have.next() == Some(w.as_bytes()))
            })
        });
        hit.or(self.unread.as_ref()).cloned()
    }
}

/// The components of a header name with `.` and inner `..` resolved and the
/// leading `..` dropped (where the lookup starts is not known); `None` when
/// it names no file.
fn components(header: &str) -> Option<Vec<&str>> {
    let mut out = Vec::new();
    for part in header.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            _ => out.push(part),
        }
    }
    let names_a_file = !matches!(header.rsplit('/').next(), None | Some("" | "." | ".."));
    (!out.is_empty() && names_a_file).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::case_scratch::Scratch;

    fn listed(files: &[&str]) -> OwnedNames {
        let mut names = OwnedNames::default();
        for f in files {
            names.add(f.as_bytes().to_vec());
        }
        names
    }

    // spec/verify.md §2.1 limit (iii), WP-242: whole components, never a
    // suffix of the characters.
    #[test]
    fn a_missing_header_names_an_owned_file_by_whole_components() {
        let names = listed(&["/p/own/api/config.h", "/p/own/myconfig.h"]);
        let hit = Some(b"/p/own/api/config.h".to_vec());
        for header in ["config.h", "api/config.h", "./api/config.h", "../own/api/config.h"] {
            assert_eq!(names.named(header), hit, "{header}");
        }
        assert_eq!(names.named("api/x/../config.h"), hit);
        assert_eq!(names.named("../../config.h"), hit);
        for header in
            ["onfig.h", "pi/config.h", "other/config.h", "config", "", "..", "api/", "api/."]
        {
            assert_eq!(names.named(header), None, "{header}");
        }
        // More components than the file's path has.
        assert_eq!(names.named("a/p/own/api/config.h"), None);
    }

    // The entries on disk: read-only parts are left out, a rebuilt entry
    // and one not made yet are in, a link counts under its own name, and a
    // directory that cannot be read may hold anything.
    #[test]
    fn the_owned_files_on_disk_are_listed_once_with_their_names() {
        let dir = Scratch::in_test_root_or_temp("skipped-include-names").unwrap();
        let dir = dir.canonicalized().unwrap();
        for sub in ["own/sub/.git", "own/ro", "gen"] {
            fs::create_dir_all(dir.join(sub)).unwrap();
        }
        for file in ["own/sub/a.h", "own/sub/.git/g.h", "own/ro/r.h", "gen/b.h"] {
            fs::write(dir.join(file), "").unwrap();
        }
        std::os::unix::fs::symlink(dir.join("own/sub/a.h"), dir.join("own/link.h")).unwrap();
        let at = |rel: &str| dir.join(rel).as_os_str().as_bytes().to_vec();
        let files = Ownership {
            owned: vec![at("own")],
            readonly: vec![at("own/ro")],
            rebuilt: vec![at("gen"), at("made/later.h")],
        };
        let names = OwnedNames::list(&files, &Image::identity());
        assert_eq!(names.named("a.h"), Some(at("own/sub/a.h")));
        assert_eq!(names.named("link.h"), Some(at("own/link.h")));
        assert_eq!(names.named("b.h"), Some(at("gen/b.h")));
        assert_eq!(names.named("later.h"), Some(at("made/later.h")));
        assert_eq!((names.named("r.h"), names.named("g.h")), (None, None));
    }

    // A directory that cannot be listed, and one whose path is too long to ask
    // for: each may hold any name, and an owned file that is listed is still
    // found first.
    #[test]
    fn an_unreadable_directory_of_the_owned_files_may_hold_every_name() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = Scratch::in_test_root_or_temp("skipped-include-unread").unwrap();
        let dir = dir.canonicalized().unwrap();
        let listed = |entry: &str| {
            let owned = dir.join(entry).as_os_str().as_bytes().to_vec();
            let files = Ownership { owned: vec![owned], readonly: vec![], rebuilt: vec![] };
            OwnedNames::list(&files, &Image::identity())
        };
        for sub in ["sealed/in", "long", "tail"] {
            fs::create_dir_all(dir.join(sub)).unwrap();
        }
        for file in ["sealed/a.h", "long/a.h"] {
            fs::write(dir.join(file), "").unwrap();
        }
        assert_eq!(listed("sealed").named("anything.h"), None);

        // Each half is short enough to make; together they pass `PATH_MAX`.
        let half = vec!["d".repeat(200); 12].join("/");
        fs::create_dir_all(dir.join("long").join(&half)).unwrap();
        fs::create_dir_all(dir.join("tail").join(&half)).unwrap();
        fs::rename(dir.join("tail"), dir.join("long").join(&half).join("tail")).unwrap();
        let long = listed("long");
        let hit = long.named("anything.h").unwrap();
        assert!(hit.starts_with(dir.join("long").as_os_str().as_bytes()));
        assert_eq!(long.named("a.h"), Some(dir.join("long/a.h").as_os_str().as_bytes().to_vec()));

        let sealed = dir.join("sealed/in");
        fs::set_permissions(&sealed, fs::Permissions::from_mode(0o000)).unwrap();
        // Root reads it all the same.
        let blind = fs::read_dir(&sealed).is_err();
        let names = listed("sealed");
        fs::set_permissions(&sealed, fs::Permissions::from_mode(0o755)).unwrap();
        let unread = sealed.as_os_str().as_bytes().to_vec();
        assert_eq!(names.named("anything.h"), blind.then_some(unread));
    }
}
