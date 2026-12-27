# mutants of --records-only and the counts
M['records-compares']=[(S+'migrate_run.rs','let with_second = a.site_ladders && !a.records_only;','let with_second = a.site_ladders;')]
M['records-accepts-open']=[(sec,'let open = Some("the comparison of what is emitted is off".to_owned());','let open = None;')]
M['later-reason-lost']=[(sec,'    if doubt.refusal.undecided && !refusal.undecided {','    if doubt.refusal.undecided && refusal.undecided && !refusal.undecided {')]
M['own-rule-as-decided']=[(sec,'|reader: &&Digest| by_compiler(reader) || self.with_undecided_rows.contains(reader);','|reader: &&Digest| by_compiler(reader);')]
M['needs-second']=[(jud,'let needs_second = site_ladders && !records_only;','let needs_second = site_ladders;')]
