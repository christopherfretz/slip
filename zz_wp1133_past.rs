// Probe for WP-1133 section 2. Append to crates/slip_cli/src/migrate_run/sweep/control/past.rs, then
// cargo test -p slip_cli --lib -- zz_past
#[cfg(test)]
mod zz_past {
    use super::*;

    /// WP-1133 spec: items of open places come after each other item that is a root, also
    /// where another plan of the run adds items.
    #[test]
    fn zz_a_root_of_a_later_plan_comes_before_open_places() {
        let item = |id: &str, kind: &str, readers: u64| {
            json_obj(vec![
                ("id", Value::Str(id.into())),
                ("kind", Value::Str(kind.into())),
                ("order", json_u64(1)),
                ("readers", json_obj(vec![("count", json_u64(readers))])),
            ])
        };
        let list = |items: Vec<Value>| json_obj(vec![("items", Value::Array(items))]);
        let mut past = LookPast::default();
        past.add(
            list(vec![item("clash", "sema_redefinition", 1), item("open", conflicts::slots::SLOT, 3)]),
            conflicts::Steps::default(),
        );
        past.add(
            list(vec![item("unwritten", "opening_not_written", 0), item("name", "denotes_other", 2)]),
            conflicts::Steps::default(),
        );
        let mut all = past.list.take().unwrap();
        let ids: Vec<_> = take_items(&mut all).iter().map(|i| word(i, "id").to_owned()).collect();
        assert_eq!(ids, ["name", "clash", "unwritten", "open"]);
    }
}
