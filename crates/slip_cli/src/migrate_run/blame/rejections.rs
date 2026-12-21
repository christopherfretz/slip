//! Compare the judge's rows, independent of the ladder's attribution, display
//! coordinates and delivery order. Repeated identical errors count separately.
use super::*;
use slip_model::hash::tagged_digest;
use slip_model::wire::Encoder;

#[derive(Default)]
pub(in crate::migrate_run) struct Rows(BTreeMap<Digest, BTreeMap<Digest, usize>>);

impl Rows {
    pub(in crate::migrate_run) fn same(&self, reader: &Digest, other: &Self) -> bool {
        self.0.get(reader) == other.0.get(reader)
    }

    fn record(&mut self, reader: Digest, row: &Encoder) -> Digest {
        let id = tagged_digest("slip.ladder.rejection.v1", row.as_bytes());
        *self.0.entry(reader).or_default().entry(id).or_default() += 1;
        id
    }

    pub(in crate::migrate_run) fn count(&self, reader: &Digest, row: &Digest) -> usize {
        self.0.get(reader).and_then(|rows| rows.get(row)).copied().unwrap_or_default()
    }

    pub(in crate::migrate_run) fn adds(&self, reader: &Digest, control: &Self) -> bool {
        let old = control.0.get(reader);
        self.0.get(reader).is_some_and(|rows| {
            rows.iter().any(|(id, n)| old.and_then(|r| r.get(id)).is_none_or(|m| n > m))
        })
    }

    pub(in crate::migrate_run) fn diagnostic(
        &mut self,
        id: Digest,
        d: &Diagnostic,
        image: &Overlay,
    ) -> Digest {
        let mut row = Encoder::new();
        row.u8(0).str(&d.message).count(d.sites.len());
        for site in &d.sites {
            let file = &site.file;
            row.u8(site.kind as u8).bytes(&file.path);
            let buffer = Content { content: file.content, size: file.size };
            point(&mut row, image, &file.path, buffer, site.lo.into());
            point(&mut row, image, &file.path, buffer, site.hi.into());
        }
        self.record(id, &row)
    }

    pub(in crate::migrate_run) fn finding(
        &mut self,
        id: Digest,
        f: &Finding,
        image: &Overlay,
    ) -> Digest {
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
        self.record(id, &row)
    }
}

// A kept byte maps to its original offset. Inside a replacement retain both
// the original cut and the offset within the written piece. A different
// buffer is never interpreted through this overlay's spans.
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
