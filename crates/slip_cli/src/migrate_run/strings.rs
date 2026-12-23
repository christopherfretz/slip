//! Names every changed stringized macro argument of the published image
//! (WP-628). A program can read such a literal, so its value can change
//! where the migration is right: the run publishes it and says so.

use std::collections::BTreeMap;
use std::sync::Arc;

use slip_model::Digest;
use slip_model::json::Value;
use slip_verify::run::Report;
use slip_verify::run::strings::StringNotes;

/// The string notes of every image verify read in this run, by overlay. A
/// round's image is not always the one that publishes (a later round, a
/// repair, a replay or a combined pass can replace it), so the notes are
/// looked up by the bytes that do.
#[derive(Default)]
pub(super) struct Read(BTreeMap<Digest, Arc<StringNotes>>);

impl Read {
    pub fn record(&mut self, overlay: Digest, report: &Report) {
        self.0.insert(overlay, Arc::new(report.string_notes()));
    }

    /// The notes of the published image, none for a run that publishes
    /// nothing.
    pub fn published(&self, overlay: Option<Digest>) -> Published {
        let notes = overlay.map(|id| self.0.get(&id).cloned());
        Published {
            overlay,
            unread: matches!(notes, Some(None)),
            notes: notes.flatten().unwrap_or_default(),
        }
    }
}

pub(super) struct Published {
    overlay: Option<Digest>,
    /// The image published without a verify reading of exactly its bytes, so
    /// its changed strings are not known. Never silent.
    unread: bool,
    notes: Arc<StringNotes>,
}

impl Published {
    /// The `strings` object of `summary.json`.
    pub fn json(&self) -> Value {
        let mut value = self.notes.json();
        if self.unread
            && let Value::Object(fields) = &mut value
        {
            fields.push(("unread".into(), Value::Bool(true)));
        }
        value
    }

    /// The store's own record of the run's strings, rewritten by every run.
    pub fn record(&self) -> Value {
        let overlay = self.overlay.map_or(Value::Null, |id| Value::Str(id.to_string()));
        Value::Object(vec![("overlay".into(), overlay), ("strings".into(), self.json())])
    }

    /// The console's `note:` lines, as `slip verify` prints them.
    pub fn lines(&self) -> String {
        if self.unread {
            return "note: stringised arguments not compared: verify did not read this image\n"
                .into();
        }
        self.notes.lines()
    }

    /// The end line's part.
    pub fn suffix(&self) -> String {
        if self.unread {
            return ", strings changed unknown".into();
        }
        match self.notes.changed() {
            0 => String::new(),
            n => format!(", strings changed {n}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No path of the driver publishes such an image. Should one come, the
    /// run says that its strings are not known, in every place.
    #[test]
    fn wp628_an_image_without_a_reading_is_never_silent() {
        let id = |n| Digest([n; 32]);
        let mut read = Read::default();
        read.0.insert(id(1), Arc::default());
        for (overlay, unread) in [(None, false), (Some(id(1)), false), (Some(id(2)), true)] {
            let published = read.published(overlay);
            assert_eq!(published.json().get("unread").is_some(), unread);
            assert_eq!(published.record().get("strings"), Some(&published.json()));
            assert_eq!(!published.lines().is_empty(), unread);
            assert_eq!(!published.suffix().is_empty(), unread);
        }
    }
}
