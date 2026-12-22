//! A survey reader for commands excluded from the semantic plan. All
//! preprocessing evidence comes from Kiln's finished record (WP-5469).
use super::{
    BTreeSet, FrontEndError, Observer, Outcome, ParseOptions, Phase, Shard, Status, Tally, Unit,
    Withheld, collect_record_inputs, fe_options, new_shard, program, real_path, rejected,
    resolve_work_dir, utf8_command,
};
use kiln_driver::front_end::{PreprocessUnit, run_preprocess};
use kiln_pp::{CondIx, DefIx, PpRecordScope, SkippedIncResolution};
use slip_model::transform::Ownership;

/// A recorded read keeps the name even when the condition tested an
/// undefined macro. Builtins and command-line macros have no defining file.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Reads {
    pub files: BTreeSet<Vec<u8>>,
    pub macros: BTreeSet<(String, Option<Vec<u8>>)>,
}

/// Keep a name for every file defining it in a selected command. Skipped
/// definitions are recorded by Kiln separately and also constrain the name.
pub fn owned_definitions(
    unit: &Unit<'_>,
    ownership: &Ownership,
) -> Option<BTreeSet<(String, Vec<u8>)>> {
    let pp = unit.pp_record()?;
    if pp.scope() != PpRecordScope::Full || !pp.is_complete() {
        return None;
    }
    let mut defs = BTreeSet::new();
    let mut add = |at, name: &str| {
        let (file, _) = unit.sm().offset_of(at)?;
        let path = unit.real_path(file)?;
        if ownership.is_owned(path) {
            defs.insert((name.to_owned(), path.to_vec()));
        }
        Some(())
    };
    for d in pp.defs().iter().filter(|d| d.source.is_file()) {
        add(d.hash, unit.interner().as_str(d.def.name()))?;
    }
    for d in pp.skipped_macros().iter().filter(|d| d.is_define()) {
        if let Some(name) = d.name() {
            add(d.hash, name)?;
        }
    }
    Some(defs)
}

fn record(
    u: &PreprocessUnit<'_, '_>,
    observer: &Observer,
    round: u64,
) -> Result<(Shard, Reads), String> {
    let pp = u.pp.record().ok_or("missing record")?;
    if pp.scope() != PpRecordScope::Full {
        return Err("partial record scope".into());
    }
    let directory = u.sm.work_dir().dir().ok_or("missing working directory")?;
    let (files, buffers, respelled) =
        collect_record_inputs(u.sm, u.consulted, directory, None, &[])?;
    let path = |f| real_path(directory, u.sm.file_name(f)).map(|(path, _)| path);
    if path(u.main_file.ok_or("missing main")?)? != observer.main.path {
        return Err("preprocessing input differs from the database".into());
    }
    let mut reads = Reads::default();
    reads.files.extend(files.iter().map(|file| file.path.clone()));
    // Kiln includes every positive lookup in an entered buffer or in
    // consulted (including probe-only hits). Both feed the shard above.
    u.lookups.ok_or("missing lookup record")?;
    for row in pp.skipped_inclusions() {
        match row.resolution {
            SkippedIncResolution::Found(f) => {
                reads.files.insert(path(f)?);
            }
            SkippedIncResolution::NotFound => {}
            SkippedIncResolution::Unresolved => {
                return Err(format!("unresolved skipped inclusion {}", row.written));
            }
        }
    }
    let definition = |ix: DefIx| -> Result<Option<Vec<u8>>, String> {
        let d = pp.def(ix);
        if !d.source.is_file() {
            return Ok(None);
        }
        let (f, _) = u.sm.offset_of(d.hash).ok_or("unlocated definition")?;
        let index = buffers
            .binary_search_by_key(&f, |&(file, _)| file)
            .map_err(|_| "unknown macro buffer")?;
        Ok(Some(files[buffers[index].1].path.clone()))
    };
    for exp in pp.exps() {
        let name = u.interner.as_str(pp.def(exp.def).def.name());
        reads.macros.insert((name.to_owned(), definition(exp.def)?));
    }
    for i in 0..pp.conds().len() {
        let cond = CondIx::from_index(i);
        if pp.reads_partial(cond) {
            return Err("partial condition reads".into());
        }
        for row in pp.reads(cond) {
            let name = u.interner.as_str(row.name);
            reads
                .macros
                .insert((name.to_owned(), row.def().map(definition).transpose()?.flatten()));
        }
    }
    let outcome = Outcome { status: Status::Ok, warnings: 0, errors: 0, message: String::new() };
    let tally = Tally { tokens: u.tokens, respelled };
    Ok((new_shard(observer, Phase::Map, round, outcome, Some((files, tally))), reads))
}

/// Run the command in its own working directory, without parsing or
/// emitting outputs. Only a complete report can supply a reader record.
pub fn survey(observer: &Observer, round: u64) -> Result<(Shard, Option<Reads>), String> {
    let (argv0, mut line) = utf8_command(&observer.command)?;
    line.splice(..0, ["-E".to_owned(), "-fkiln-reproducible-time".to_owned()]);
    let prog = program(&argv0);
    let options = ParseOptions {
        pp_record: true,
        resolve_skipped_includes: true,
        lookups: true,
        ..ParseOptions::default()
    };
    let opts = fe_options(options, None, resolve_work_dir(&observer.command.directory)?);
    let report = run_preprocess(&prog, &line, opts, |u| record(u, observer, round));
    let reason = match report {
        Err(e @ (FrontEndError::NotPreprocess | FrontEndError::NotOneInput)) => {
            format!("not_preprocessable: {e:?}")
        }
        Err(e) => format!("incomplete: {e}"),
        Ok(report) => match report.into_value() {
            Ok(Ok((shard, reads))) => return Ok((shard, Some(reads))),
            Ok(Err(e)) => format!("incomplete: {e}"),
            Err(Withheld::CutShort(c)) => format!("incomplete: {:?}", c.cause),
            Err(e) => format!("not_preprocessable: {e:?}"),
        },
    };
    Ok((new_shard(observer, Phase::Map, round, rejected(&reason), None), None))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::case_scratch::Scratch;
    use crate::tree::Tree;
    use kiln_driver::front_end::ConsultedKind;

    #[test]
    fn preprocessing_lists_unentered_has_include_hits_as_consulted_probes() {
        let scratch = Scratch::in_test_root_or_temp("wp499-probe").unwrap();
        let tree = Tree::new(
            &scratch,
            "case",
            &[
                ("probe.S", b"#if __has_include(\"h.h\")\n#endif\n"),
                ("h.h", b"#error not entered\n"),
            ],
        )
        .unwrap();
        let opts = fe_options(
            ParseOptions { pp_record: true, lookups: true, ..ParseOptions::default() },
            None,
            tree.root().to_owned(),
        );
        run_preprocess("clang", &["-E".into(), "probe.S".into()], opts, |u| {
            assert!(u.asm);
            assert!(
                u.consulted.iter().any(|hit| hit.kind == ConsultedKind::Probe
                    && std::path::Path::new(&hit.path).ends_with("h.h")),
                "{:?}",
                u.consulted
            );
        })
        .unwrap()
        .into_value()
        .unwrap();
    }
}
