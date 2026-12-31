//! A completed, error-free unit for verify step 4 only. No compilation
//! resumes from this state. The caller revalidates the original inputs
//! and runs the entire digest, comparison and localisation afresh.

use kiln_lex::{CStd, Std};
use kiln_snap::{Reader, Writer};

use super::{
    Args, Ast, FileId, FileRef, LexOptions, Observer, Oven, PpRecord, SourceManager, TokenStarts,
    Unit, WorkDir, front_end_line, kiln_switch_in_environment, main_exposure_of, program,
    resolve_work_dir, utf8_command,
};

const STANDARDS: [Std; 8] = [
    Std::Cxx98,
    Std::Cxx03,
    Std::Cxx11,
    Std::Cxx14,
    Std::Cxx17,
    Std::Cxx20,
    Std::Cxx23,
    Std::Cxx26,
];
const C_STANDARDS: [Option<CStd>; 6] =
    [None, Some(CStd::C89), Some(CStd::C99), Some(CStd::C11), Some(CStd::C17), Some(CStd::C23)];

fn write_lex(w: &mut Writer, lex: LexOptions) -> Option<()> {
    let LexOptions {
        std,
        c,
        gnu,
        trigraphs,
        dollar_in_identifiers,
        keep_comments,
        reflection,
        preprocessed_output,
        clang19,
        asm,
        digraphs,
    } = lex;
    w.length(STANDARDS.iter().position(|&s| s == std)?);
    w.length(C_STANDARDS.iter().position(|&s| s == c)?);
    w.put(&[
        gnu,
        trigraphs,
        dollar_in_identifiers,
        keep_comments,
        reflection,
        preprocessed_output,
        clang19,
        asm,
        digraphs,
    ]);
    Some(())
}

fn read_lex(r: &mut Reader<'_>) -> Option<LexOptions> {
    let std = *STANDARDS.get(r.length().ok()?)?;
    let c = *C_STANDARDS.get(r.length().ok()?)?;
    let [
        gnu,
        trigraphs,
        dollar_in_identifiers,
        keep_comments,
        reflection,
        preprocessed_output,
        clang19,
        asm,
        digraphs,
    ] = r.get().ok()?;
    Some(LexOptions {
        std,
        c,
        gnu,
        trigraphs,
        dollar_in_identifiers,
        keep_comments,
        reflection,
        preprocessed_output,
        clang19,
        asm,
        digraphs,
    })
}

impl Unit<'_> {
    /// The Kiln state read by verify's pre-image walk, including the
    /// optional full preprocessing record and the file-to-input mapping.
    /// This is not a PCH, a placement unit, or a post-image parse.
    pub fn verify_snapshot(&self) -> Option<Vec<u8>> {
        if self.errors != 0 || !self.ast.written_refs.subst_keys_on() {
            return None;
        }
        let mut w = Writer::new();
        w.put(self.sm);
        w.put(self.ast);
        self.ast.put_written_refs(&mut w);
        self.oven.snap_put(&mut w).ok()?;
        w.put(&self.pp_record.is_some());
        if let Some(pp) = self.pp_record {
            w.put(pp);
        }
        write_lex(&mut w, self.lex)?;
        w.put(&self.main_file);
        w.length(self.buffers.len());
        for &(file, index) in self.buffers {
            w.put(&file);
            w.length(index);
        }
        Some(w.into_bytes())
    }
}

/// Run only verify's pre-image walk on a completed unit. `inputs` and
/// `observer` must have been matched to the snapshot by the caller.
/// A missing or unreadable snapshot is a cache miss.
pub fn with_verify_snapshot<T: Send>(
    observer: &Observer,
    inputs: &[FileRef],
    bytes: &[u8],
    f: impl FnOnce(&Unit<'_>) -> T + Send,
) -> Option<T> {
    if kiln_switch_in_environment().is_some() {
        return None;
    }
    let (argv0, rest) = utf8_command(&observer.command).ok()?;
    let line = front_end_line(&rest);
    let size = kiln_driver::templ_opts::stack_size_of(&line);
    let given = crate::main_file::given_main(&Args::parse_as(&program(&argv0), &line));
    let dir = resolve_work_dir(&observer.command.directory).ok()?;
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("kiln".into())
            .stack_size(size)
            .spawn_scoped(scope, move || {
                kiln_sema::stack_guard::StackGuard::install(size);
                let mut r = Reader::new(bytes);
                let sm: SourceManager = r.get().ok()?;
                sm.set_work_dir(WorkDir::at(&dir).ok()?);
                let mut ast: Ast = r.get().ok()?;
                ast.get_written_refs(&mut r, (true, true), u32::try_from(sm.file_count()).ok()?)
                    .ok()?;
                let mut oven = Oven::new(kiln_oven::Budget::default());
                oven.snap_restore(&mut r).ok()?;
                let pp: Option<PpRecord> = if r.get().ok()? { Some(r.get().ok()?) } else { None };
                let lex = read_lex(&mut r)?;
                let main_file = r.get().ok()?;
                let mut buffers: Vec<(FileId, usize)> = Vec::new();
                for _ in 0..r.length().ok()? {
                    let file = r.get().ok()?;
                    let index = r.length().ok()?;
                    inputs.get(index)?;
                    buffers.push((file, index));
                }
                r.finish().ok()?;
                let interner = ast.symbols();
                let inclusions = pp.as_ref().map(|rec| {
                    crate::inclusions::Inclusions::from_record(rec, &sm, interner, main_file)
                });
                let main_exposure = main_exposure_of(&given, main_file, &ast, &buffers, inputs);
                Some(f(&Unit {
                    ast: &ast,
                    sm: &sm,
                    oven: &oven,
                    pp_record: pp.as_ref(),
                    inclusions: inclusions.as_ref(),
                    lookups: None,
                    interner,
                    lex,
                    parse_options: None,
                    token_starts: TokenStarts::default(),
                    main_file,
                    main_exposure,
                    buffers: &buffers,
                    inputs,
                    errors: 0,
                    placement: None,
                    placement_checks: None,
                    fact_placement: None,
                    one_policy: std::sync::OnceLock::new(),
                    placement_discovery: std::sync::Mutex::default(),
                    file_names: std::sync::Mutex::default(),
                    outcome: None,
                    spelling: None,
                    ask_name_dependencies: None,
                    name_dependencies: std::sync::OnceLock::new(),
                    literal_table: false,
                }))
            })
            .ok()?
            .join()
            .ok()?
    })
}
