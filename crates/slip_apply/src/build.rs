//! `plan` and `build` (`spec/edits.md` §7.1): delegates layout, expansion
//! lengths and landing computation to [`slip_model::landings`], then builds
//! post-images in layout order.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;
use slip_model::edits::Place;
use slip_model::editset::EditSet;
use slip_model::formats;
use slip_model::hash::content_digest;
pub use slip_model::landings::POST_MAX;
use slip_model::landings::{Layout, LayoutError};
use slip_model::overlay::{Content, HeadMember, HeadObligation, Obligation, Overlay, OverlayFile};

use crate::compose::{LineCounts, Work};
use crate::{ApplyError, Built, Files};

fn map_layout_error(e: LayoutError) -> ApplyError {
    match e {
        LayoutError::NotAccepted => ApplyError::NotAccepted,
        LayoutError::Invalid(s) => ApplyError::Invalid(s),
        LayoutError::TooLarge(p) => ApplyError::TooLarge(p),
        LayoutError::DependentWithInsertions => ApplyError::Invalid(e.to_string()),
    }
}

pub(crate) fn layout(set: &EditSet) -> Result<Layout<'_>, ApplyError> {
    slip_model::landings::layout(set).map_err(map_layout_error)
}

/// §7.1 steps 2 and 3 without the files' bytes.
pub fn plan(set: &EditSet) -> Result<Vec<u64>, ApplyError> {
    let lay = layout(set)?;
    Ok(lay.lengths[..lay.edits()].to_vec())
}

/// An overlay names a file once (`spec/edits.md` §7.1; WP-074's second
/// review, F1): two files of `set` that are one file now (the same device
/// and inode: two hard links) would give it two post-images. `Invalid`
/// naming both paths, in path order, for the first such pair; a path that
/// finds nothing is left to the reads after (`StaleFile`). One `stat` per
/// file of the set. What the builder asks first, before any post-image is
/// made or handed to its sink, and what `slip reduce` asks of the edit
/// set it makes before publishing it.
pub fn one_name_per_file(set: &EditSet, files: &dyn Files) -> Result<(), ApplyError> {
    let mut seen: std::collections::HashMap<(u64, u64), usize> = std::collections::HashMap::new();
    for (f, file) in set.files.iter().enumerate() {
        let id = files
            .identity(&file.path)
            .map_err(|e| ApplyError::Io(file.path.clone(), e.to_string()))?;
        let Some(id) = id else { continue };
        if let Some(&g) = seen.get(&id) {
            return Err(ApplyError::Invalid(format!(
                "{} and {} are one file (device {}, inode {}): an overlay names a file once \
                 (spec/edits.md §7.1)",
                String::from_utf8_lossy(&set.files[g].path),
                String::from_utf8_lossy(&file.path),
                id.0,
                id.1
            )));
        }
        seen.insert(id, f);
    }
    Ok(())
}

/// §7.1: the overlay and the post-image bytes, collected.
pub fn build(set: &EditSet, set_id: Digest, files: &dyn Files) -> Result<Built, ApplyError> {
    let mut blobs = Vec::new();
    let overlay = build_into(set, set_id, files, &mut |f, bytes| {
        blobs.push((f.post.content, bytes.to_vec()));
        Ok(())
    })?;
    Ok(Built { overlay, blobs })
}

/// `build` with a sink: called once per overlay file, in path order, with
/// the post-image bytes. On an error the sink may have been called for
/// the files before (`spec/landed/edits/WP-063.md` §2); never for a set
/// two of whose files are one file ([`one_name_per_file`], asked first).
pub fn build_into(
    set: &EditSet,
    set_id: Digest,
    files: &dyn Files,
    sink: &mut dyn FnMut(&OverlayFile, &[u8]) -> std::io::Result<()>,
) -> Result<Overlay, ApplyError> {
    build_into_with_kept_spellings(set, set_id, files, &[], sink)
}

/// Builds an overlay with binding obligations on unchanged identifier ranges.
/// Each place must be a keep in the reduced set. The expected key is in the
/// pre-image key space, as for a spelled replacement.
///
/// # Errors
/// The errors of [`build_into`], or a retained spelling whose bytes are edited
/// or whose range is not kept by the accepted set.
pub fn build_into_with_kept_spellings(
    set: &EditSet,
    set_id: Digest,
    files: &dyn Files,
    kept_spellings: &[(Place, Digest)],
    sink: &mut dyn FnMut(&OverlayFile, &[u8]) -> std::io::Result<()>,
) -> Result<Overlay, ApplyError> {
    build_into_with_obligations(set, set_id, files, kept_spellings, &[], sink)
}

/// A head obligation in the pre-image (`spec/landed/verify/WP-385.md`):
/// `file` an index of the edit set's files, `hi` the end of the anchor's
/// carrier in its pre-image, `members` the anchors' spellings and the keys
/// they denote there. The builder maps `hi` through the applied spans to
/// the overlay's [`HeadObligation`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreHead {
    pub file: u64,
    pub hi: u64,
    pub members: Vec<HeadMember>,
}

/// [`build_into_with_kept_spellings`] with head obligations: the edit map
/// of WP-385. Head obligations at one `(file, hi)` merge into one, their
/// members' union.
///
/// # Errors
/// The errors of [`build_into_with_kept_spellings`], or a head obligation
/// whose file is not one of the set's, whose `hi` is 0 or past the
/// pre-image, whose carrier's last byte an edit replaces (the edit reaches
/// the anchor), with no member or an empty spelling, or one spelling meant
/// as two entities (`uses_disagree`).
pub fn build_into_with_obligations(
    set: &EditSet,
    set_id: Digest,
    files: &dyn Files,
    kept_spellings: &[(Place, Digest)],
    heads: &[PreHead],
    sink: &mut dyn FnMut(&OverlayFile, &[u8]) -> std::io::Result<()>,
) -> Result<Overlay, ApplyError> {
    build_counted(set, set_id, files, kept_spellings, heads, sink).map(|(overlay, _)| overlay)
}

/// [`build_into_with_obligations`], and what apply did to line numbers: the
/// `#line` directives it wrote, one after each run of insertions that no line
/// could take, and the uses of replace edits that shift lines
/// (`spec/landed/edits/WP-390.md` §3, §4). A migration reports both.
///
/// # Errors
/// The errors of [`build_into_with_obligations`].
pub fn build_counted(
    set: &EditSet,
    set_id: Digest,
    files: &dyn Files,
    kept_spellings: &[(Place, Digest)],
    heads: &[PreHead],
    sink: &mut dyn FnMut(&OverlayFile, &[u8]) -> std::io::Result<()>,
) -> Result<(Overlay, LineCounts), ApplyError> {
    let lay = overlay_layout(set, set_id)?;
    one_name_per_file(set, files)?;
    let kept_by_file = group_kept_spellings(set, kept_spellings)?;
    let heads_by_file = merge_heads(set, heads)?;
    let mut work = Work::new(&lay);
    let mut out_files = Vec::new();
    let has_inserts = !set.insertions.edits.is_empty();
    let mut overlay_index = vec![None; set.files.len()];
    let mut spellings = Vec::new();
    let mut head_out = Vec::new();
    for (f, slot) in overlay_index.iter_mut().enumerate() {
        let file = &set.files[f];
        let has_residue = set.residue.binary_search_by(|site| site.path.cmp(&file.path)).is_ok();
        let kept = kept_by_file.get(&(f as u64));
        let file_heads = heads_by_file.get(&(f as u64));
        let (post, spells, spans) = if lay.post_sizes[f].is_some() {
            work.post_image(f, files)?
        } else if kept.is_some() || file_heads.is_some() || has_residue {
            (read_checked(set, f, files)?, Vec::new(), Vec::new())
        } else {
            continue;
        };
        let size = post.len() as u64;
        if size > POST_MAX {
            return Err(ApplyError::TooLarge(set.files[f].path.clone()));
        }
        if let Some(planned_size) = lay.post_sizes[f].filter(|_| !has_inserts) {
            assert_eq!(size, planned_size, "a post-image has the length plan computed");
        }
        let entry = OverlayFile {
            path: file.path.clone(),
            pre: Content { size: file.size, content: file.content },
            post: Content { size, content: content_digest(&post) },
            spans,
        };
        sink(&entry, &post).map_err(|e| ApplyError::Io(file.path.clone(), e.to_string()))?;
        let ofile = out_files.len() as u64;
        *slot = Some(ofile);
        for &(place, key) in kept.into_iter().flatten() {
            let (lo, hi) = kept_post_range(&entry, place)?;
            spellings.push(Obligation { file: ofile, lo, hi, key });
        }
        for (&hi, members) in file_heads.into_iter().flatten() {
            let place = Place { file: f as u64, lo: hi - 1, hi };
            let (_, hi) = kept_post_range(&entry, place).map_err(|_| {
                ApplyError::Invalid(format!(
                    "head obligation at {}:{hi}: an edit reaches the anchor's carrier",
                    String::from_utf8_lossy(&file.path)
                ))
            })?;
            let members =
                members.iter().map(|(ident, &key)| HeadMember { ident: ident.clone(), key });
            head_out.push(HeadObligation { file: ofile, hi, members: members.collect() });
        }
        out_files.push(entry);
        if has_inserts {
            spellings.extend(spells.into_iter().map(|(lo, hi, key)| Obligation {
                file: ofile,
                lo,
                hi,
                key,
            }));
        }
    }
    let line_counts = work.line_counts;
    drop(work);
    if !has_inserts {
        lay.for_each_spelled(|s| {
            spellings.push(Obligation {
                file: overlay_index[s.file].expect("every landing is in an edited file"),
                lo: s.lo,
                hi: s.hi,
                key: s.key,
            });
        })
        .map_err(map_layout_error)?;
    }
    spellings.sort_unstable();
    assert!(
        spellings.windows(2).all(|w| w[0] < w[1]),
        "two landings of spelled text are distinct ranges of a post-image"
    );
    let overlay = Overlay {
        edits: set_id,
        files: out_files,
        spellings,
        heads: head_out,
        spelling_roles: Vec::new(),
        residue: set.residue.clone(),
    };
    debug_assert_eq!(overlay.validate(), Ok(()), "build makes a valid overlay");
    Ok((overlay, line_counts))
}

fn overlay_layout(set: &EditSet, set_id: Digest) -> Result<Layout<'_>, ApplyError> {
    let lay = layout(set)?;
    if set.is_flat() && !set.has_edits() && set.residue.is_empty() {
        return Err(ApplyError::Invalid("an empty flat image needs no overlay".to_owned()));
    }
    match formats::content_id(&set.to_bytes()) {
        Ok(id) if id == set_id => {}
        _ => {
            return Err(ApplyError::Invalid(
                "the edit set id is not the content id of the edit set".to_string(),
            ));
        }
    }
    Ok(lay)
}

type KeptSpellings = BTreeMap<u64, BTreeSet<(Place, Digest)>>;

fn group_kept_spellings(
    set: &EditSet,
    spellings: &[(Place, Digest)],
) -> Result<KeptSpellings, ApplyError> {
    let mut by_file = KeptSpellings::new();
    for &(place, key) in spellings {
        if place.lo >= place.hi || set.kept.binary_search(&place).is_err() {
            return Err(ApplyError::Invalid(format!("spelling site {place:?} was not kept")));
        }
        by_file.entry(place.file).or_default().insert((place, key));
    }
    Ok(by_file)
}

/// The head obligations by file and `hi`, each one's members by spelling
/// (`build_into_with_obligations`): one spelling with two keys at one
/// `(file, hi)` is `uses_disagree`.
type Heads = BTreeMap<u64, BTreeMap<u64, BTreeMap<Vec<u8>, Digest>>>;

fn merge_heads(set: &EditSet, heads: &[PreHead]) -> Result<Heads, ApplyError> {
    let mut out = Heads::new();
    for h in heads {
        let size = usize::try_from(h.file).ok().and_then(|f| set.files.get(f)).map(|f| f.size);
        let Some(size) = size else {
            return Err(ApplyError::Invalid(format!(
                "head obligation file {} is not the set's",
                h.file
            )));
        };
        if h.hi == 0 || h.hi > size {
            return Err(ApplyError::Invalid(format!(
                "head obligation end {} is not within its pre-image",
                h.hi
            )));
        }
        if h.members.is_empty() || h.members.iter().any(|m| m.ident.is_empty()) {
            return Err(ApplyError::Invalid(
                "a head obligation has no member, or a member with no spelling".to_string(),
            ));
        }
        let at = out.entry(h.file).or_default().entry(h.hi).or_default();
        for m in &h.members {
            if *at.entry(m.ident.clone()).or_insert(m.key) != m.key {
                return Err(ApplyError::Invalid(format!(
                    "head obligation at {}: `{}` meant as two entities (uses_disagree)",
                    h.hi,
                    String::from_utf8_lossy(&m.ident)
                )));
            }
        }
    }
    Ok(out)
}

/// Locate unchanged bytes using the last applied edit before the keep.
///
/// # Errors
/// The range is outside the pre-image or meets an applied edit.
fn kept_post_range(file: &OverlayFile, place: Place) -> Result<(u64, u64), ApplyError> {
    file.kept_post_range(place.lo, place.hi)
        .ok_or_else(|| ApplyError::Invalid(format!("retained spelling {place:?} meets an edit")))
}

/// Reads one file of the pre-image and checks it against its `FileRef`.
pub(crate) fn read_checked(
    set: &EditSet,
    f: usize,
    files: &dyn Files,
) -> Result<Vec<u8>, ApplyError> {
    read_file_checked(&set.files[f], files)
}

pub(crate) fn read_file_checked(
    file: &slip_model::FileRef,
    files: &dyn Files,
) -> Result<Vec<u8>, ApplyError> {
    match files.read(&file.path) {
        Ok(bytes) if bytes.len() as u64 == file.size && content_digest(&bytes) == file.content => {
            Ok(bytes)
        }
        _ => Err(ApplyError::StaleFile(file.path.clone())),
    }
}
