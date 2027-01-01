//! Programs of older tests whose run ends otherwise since a row without a known place does
//! not bar a reader with an equal digest (`spec/landed/migrate/WP-1104.md`).
use super::emitted_images::{clang, gccs};
use super::wp584_compilers::{code_at, published};
use super::*;

/// The run published the image, with the lines `patch`, and lists the row that it released.
/// The program returns `value` before and after with every compiler. Of `src` the run
/// changed `file` alone.
pub(super) fn published_right(
    (at, root): (&str, &Path),
    standard: &str,
    file: &str,
    patch: &[&str],
    value: i32,
) {
    let summary = released(at, root);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{at}: {summary:?}");
    let text = fs::read_to_string(root.join("final.patch")).unwrap();
    let header = |line: &&str| line.starts_with("+++") || line.starts_with("---");
    let edited = text.lines().filter(|line| line.starts_with(['+', '-']) && !header(line));
    assert_eq!(edited.collect::<Vec<_>>(), patch, "{at}");
    let image = published(root);
    for compiler in [clang()].into_iter().chain(gccs(at)) {
        for file in [&root.join("src").join(file), &image] {
            let code = code_at(standard, root, (compiler.build)(), file);
            assert_eq!(code, Some(value), "{at}, {}: {}", compiler.name, file.display());
        }
    }
}

/// The summary of a run that released a row without a place in its one reader.
pub(super) fn released(at: &str, root: &Path) -> Value {
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let listed = get_field(&summary, "released_by_digest").unwrap();
    assert_eq!(get_u64(listed, "readers"), Some(1), "{at}: {listed:?}");
    summary
}
