//! The list with which the one pass ends, for tests whose programs `--back-out`
//! published a smaller move of, or nothing (`docs/wp/WP-1070.md`). The one pass
//! names the causes and publishes nothing. A second run declares what stays, with
//! `stay` lines that the list proposes, and publishes.

use super::*;

/// The options `more`, those of the one pass, and the directory of its list, where
/// [`list_of`] reads it.
pub(super) fn one_pass_in(root: &Path, more: &[&str]) -> Vec<String> {
    let rounds = root.join("rounds").into_os_string().into_string().unwrap();
    let options = [more, &ONE_PASS].concat().into_iter().map(str::to_owned);
    options.chain(["--rounds-dir".to_owned(), rounds]).collect()
}

/// The list of a run that published nothing.
#[derive(Debug)]
pub(super) struct List {
    /// The kind and the place of each cause, `kind file:line`, sorted, each once.
    pub(super) causes: Vec<String>,
    /// What it says of each item.
    pub(super) said: Vec<String>,
    /// The `stay` lines that it proposes.
    stays: Vec<String>,
}

/// The run in `root` ended with `conflicts` and wrote no image ([`causes_of`]).
pub(super) fn list_of(root: &Path, ended: &(i32, String)) -> List {
    let mut causes = causes_of(root, ended);
    causes.dedup();
    let list = json::parse(&fs::read(root.join("rounds/conflicts.json")).unwrap()).unwrap();
    let rows = |value: &Value, key: &str| {
        get_field(value, key).and_then(Value::as_array).unwrap_or_default().to_vec()
    };
    let items = rows(&list, "items");
    let mut said: Vec<_> =
        items.iter().map(|item| get_str(item, "message").unwrap().to_owned()).collect();
    said.extend(items.iter().flat_map(records_in).map(|record| {
        let [kind, entity] = ["kind", "entity"].map(|key| get_str(record, key).unwrap());
        format!("{kind}: {entity}")
    }));
    let steps = items.iter().flat_map(|item| rows(item, "resolutions"));
    let stays = steps.filter(|step| get_str(step, "step") == Some("stay"));
    let stays = stays.filter_map(|step| Some(get_str(&step, "line")?.to_owned())).collect();
    List { causes, said, stays }
}

impl List {
    /// Each line of `steps` is one that the list proposes.
    pub(super) fn proposes(&self, steps: &str, at: &str) {
        for line in steps.lines() {
            assert!(self.stays.iter().any(|stay| stay == line), "{at}: {line}: {self:?}");
        }
    }
}
