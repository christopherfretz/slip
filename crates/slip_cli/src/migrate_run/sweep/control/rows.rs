//! What makes two rejection rows of one reader the same row: the judge's own
//! words and places, in the coordinates of the original files. Neither the
//! ladder's attribution nor the order of delivery takes part.
use super::*;
use crate::verify_diagnostics::Diagnostic;
use slip_model::hash::tagged_digest;
use slip_model::verdict::Finding;
use slip_model::wire::Encoder;

fn digest(row: &Encoder) -> Digest {
    tagged_digest("slip.control.rejection.v1", row.as_bytes())
}

pub(super) fn diagnostic(d: &Diagnostic, image: &Overlay) -> Digest {
    let mut row = Encoder::new();
    row.u8(0).str(&d.message).count(d.sites.len());
    for site in &d.sites {
        let file = &site.file;
        row.u8(site.kind as u8).bytes(&file.path);
        let buffer = Content { content: file.content, size: file.size };
        point(&mut row, image, &file.path, buffer, site.lo.into());
        point(&mut row, image, &file.path, buffer, site.hi.into());
    }
    digest(&row)
}

pub(super) fn finding(f: &Finding, image: &Overlay) -> Digest {
    let mut row = Encoder::new();
    row.u8(1).u8(f.kind as u8).bytes(&f.file);
    for key in [f.key, f.pre, f.post] {
        row.bool(key.is_some());
        if let Some(key) = key {
            row.digest(&key);
        }
    }
    row.bool(f.location.is_some());
    if let Some(location) = &f.location {
        for (mark, post) in [(&location.pre, false), (&location.post, true)] {
            row.bytes(&mark.file).str(&mark.node).str(&mark.what);
            row.bool(mark.source.is_some());
            if let Some(src) = mark.source {
                if post {
                    point(&mut row, image, &mark.file, src.buffer, src.offset);
                } else {
                    row.digest(&src.buffer.content).uv(src.offset);
                }
            }
        }
    }
    digest(&row)
}

/// A row that no single error states: `reason`, about `subject`.
pub(super) fn named(reason: &str, subject: Digest) -> Digest {
    let mut row = Encoder::new();
    row.u8(2).str(reason).digest(&subject);
    digest(&row)
}

/// The `n`th repeat of a row in one reader is a row of its own.
pub(super) fn repeat(first: Digest, n: usize) -> Digest {
    let mut row = Encoder::new();
    row.digest(&first).count(n);
    tagged_digest("slip.control.repeat.v1", row.as_bytes())
}

// A kept byte maps to its original offset. Inside a replacement keep both
// the original cut and the offset within the written piece. A different
// buffer is never read through this overlay's spans.
fn point(row: &mut Encoder, image: &Overlay, path: &[u8], buffer: Content, offset: u64) {
    let Some(file) = image
        .find(path)
        .map(|i| &image.files[i])
        .filter(|f| f.post == buffer && offset <= buffer.size)
    else {
        row.u8(0).digest(&buffer.content).uv(offset);
        return;
    };
    let i = file.spans.partition_point(|s| s.post_hi <= offset);
    if let Some(span) = file.spans.get(i).filter(|s| s.post_lo <= offset) {
        row.u8(1)
            .digest(&file.pre.content)
            .uv(span.pre_lo)
            .uv(span.pre_hi)
            .uv(span.post_hi - span.post_lo)
            .uv(offset - span.post_lo);
    } else {
        let pre = i.checked_sub(1).map_or(offset, |n| {
            let s = file.spans[n];
            s.pre_hi + (offset - s.post_hi)
        });
        row.u8(0).digest(&file.pre.content).uv(pre);
    }
}
