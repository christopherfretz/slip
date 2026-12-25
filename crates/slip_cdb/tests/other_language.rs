//! `spec/cdb.md` §6.3: a refused command whose sources are of a language that
//! is no C, C++ or Objective-C(++) has a reason of its own, and one that may
//! compile C++ keeps the reason it was refused for.

mod common;

use common::{TempDir, strings};
use slip_cdb::check::{ByExtension, FrontEndCheck, Rejection};
use slip_cdb::plan::{Source, Tool, build};
use slip_model::json::{Value, write_pretty};
use slip_model::{Command, FORTRAN, FORTRAN_PREPROCESSED, Language, Plan, Reason};

/// Refuses the options that the front end does not know.
struct KnowsNoFortran;

impl FrontEndCheck for KnowsNoFortran {
    fn check(&self, command: &Command, main: &[u8]) -> Result<Language, Rejection> {
        for flag in ["-cpp", "-fpp", "-Jmod"] {
            if command.argv.iter().any(|a| a == flag.as_bytes()) {
                return Err(Rejection::UnsupportedFlag(flag.to_owned()));
            }
        }
        ByExtension.check(command, main)
    }
}

struct AcceptsAll;

impl FrontEndCheck for AcceptsAll {
    fn check(&self, _: &Command, _: &[u8]) -> Result<Language, Rejection> {
        Ok(Language::Cxx)
    }
}

/// The plan of one command. Every file but those named `gone` exists.
fn plan(file: &str, arguments: &str, check: &dyn FrontEndCheck) -> Plan {
    let t = TempDir::new("other-language");
    t.write("mod/keep", "");
    t.write("mods.d/keep", "");
    t.write("options", "-x c++");
    let words: Vec<&str> = arguments.split(' ').collect();
    for word in words.iter().skip(1).chain([&file]) {
        let source = !word.starts_with(['-', '@']) && !word.contains("gone") && *word != "mods.d";
        if source && word.contains('.') {
            t.write(word, "");
        }
    }
    let row = Value::Object(vec![
        ("directory".into(), Value::Str(t.dir().to_owned())),
        ("file".into(), Value::Str(file.to_owned())),
        ("arguments".into(), Value::Array(strings(&words).into_iter().map(Value::Str).collect())),
    ]);
    let path = t.write("cdb.json", write_pretty(&Value::Array(vec![row])).unwrap());
    let tool = Tool { slip: "0.0.0".into(), kiln: "1.3.0".into() };
    let plan = build(&[Source { name: "one".into(), path }], check, &tool, 1).unwrap();
    plan.validate().unwrap();
    plan
}

/// The reason and the detail of the one exclusion.
fn excluded(file: &str, arguments: &str) -> (Reason, String) {
    let plan = plan(file, arguments, &KnowsNoFortran);
    let [x] = &plan.excluded[..] else { panic!("{arguments}: {plan:?}") };
    assert_eq!(x.file, file.as_bytes(), "{arguments}");
    (x.reason, x.detail.clone())
}

#[test]
fn s6_3_fortran_by_extension_and_by_x() {
    for extension in ["f", "for", "ftn", "f77", "f90", "f95", "f03", "f08"] {
        let file = format!("s/x.{extension}");
        let got = excluded(&file, &format!("gfortran -std=legacy -c {file} -o x.o"));
        assert_eq!(got, (Reason::OtherLanguage, FORTRAN.to_owned()), "{file}");
    }
    for extension in ["F", "FOR", "FTN", "fpp", "FPP", "F77", "F90", "F95", "F03", "F08"] {
        let file = format!("s/x.{extension}");
        let got = excluded(&file, &format!("gfortran -c {file} -o x.o"));
        assert_eq!(got, (Reason::OtherLanguage, FORTRAN_PREPROCESSED.to_owned()), "{file}");
    }
    for (file, arguments, detail) in [
        // The flag, not the extension, is what the front end refuses.
        ("x.f90", "gfortran -cpp -c x.f90", FORTRAN_PREPROCESSED),
        ("x.f90", "ifx -fpp -c x.f90", FORTRAN_PREPROCESSED),
        ("x.f90", "gfortran -Jmod -c x.f90", FORTRAN),
        // The scan reads the value of `-J` as a second input.
        ("x.f90", "gfortran -J mod -c x.f90", FORTRAN),
        ("x.f90", "gfortran -J not_yet -c x.f90", FORTRAN),
        // The directory's name looks like a source's.
        ("x.f90", "gfortran -c x.f90 -J mods.d", FORTRAN),
        // The build makes it.
        ("gone.f90", "gfortran -c gone.f90", FORTRAN),
        ("x.inc", "gfortran -x f95 -c x.inc", FORTRAN),
        ("x.inc", "gfortran -xf77 -c x.inc", FORTRAN),
        ("x.f90", "gfortran -x f95-cpp-input -c x.f90", FORTRAN_PREPROCESSED),
        ("x.cpp", "gcc -x c++ -x f77-cpp-input -c x.cpp", FORTRAN_PREPROCESSED),
        ("x.f90", "ccache gfortran -c x.f90", FORTRAN),
        // Whatever the compiler is called.
        ("x.f90", "g++ -c x.f90", FORTRAN),
        ("./x.f90", "gfortran -c s/../x.f90 s/y.f90", FORTRAN),
    ] {
        let got = excluded(file, arguments);
        assert_eq!(got, (Reason::OtherLanguage, detail.to_owned()), "{arguments}");
    }
}

#[test]
fn s6_3_what_may_be_cxx_keeps_its_reason() {
    for (file, arguments, reason) in [
        ("x.cu", "nvcc -c x.cu", Reason::UnsupportedLanguage),
        ("x.tpp", "g++ -c x.tpp", Reason::UnsupportedLanguage),
        ("x.d", "gdc -c x.d", Reason::UnsupportedLanguage),
        ("x.sx", "gcc -c x.sx", Reason::UnsupportedLanguage),
        ("x.cpp", "g++ -x cuda -c x.cpp", Reason::UnsupportedLanguage),
        ("x.f90", "gfortran -x weird -c x.f90", Reason::UnsupportedLanguage),
        // C++ hides behind it.
        ("x.f90", "gfortran -c x.f90 y.cpp", Reason::MalformedEntry),
        ("x.f90", "gfortran -c x.f90 gone.cpp", Reason::MalformedEntry),
        ("x.f90", "gfortran -c x.f90 y.tpp", Reason::MalformedEntry),
        ("x.f90", "gfortran -c x.f90 -x c++ y.f90", Reason::MalformedEntry),
        ("x.f90", "gfortran -c x.f90 -", Reason::MalformedEntry),
        ("y.cpp", "gfortran -c x.f90", Reason::MalformedEntry),
        ("x.f90", "cl /c x.f90", Reason::UnsupportedCompiler),
        // It compiles nothing.
        ("x.f90", "gfortran -E x.f90", Reason::NotACompile),
        ("x.o", "gfortran x.o -o x", Reason::NotACompile),
        ("x.S", "gcc -c x.S", Reason::NotACompile),
    ] {
        assert_eq!(excluded(file, arguments).0, reason, "{arguments}");
    }
}

/// It is a reason to be refused, never what refuses.
#[test]
fn s6_3_an_accepted_command_stays() {
    for (file, arguments) in [
        ("x.f90", "g++ -x c++ -c x.f90"),
        ("x.f90", "g++ @options -c x.f90"),
        ("x.cpp", "gfortran -c x.cpp"),
    ] {
        let plan = plan(file, arguments, &KnowsNoFortran);
        assert_eq!((plan.observers.len(), &plan.excluded[..]), (1, &[][..]), "{arguments}");
    }
    let plan = plan("x.f90", "gfortran -c x.f90", &AcceptsAll);
    assert_eq!((plan.observers.len(), &plan.excluded[..]), (1, &[][..]));
}

/// Preprocessed Fortran can include a C header of a build that the database
/// does not show: with that premise only it is beside the run.
#[test]
fn s6_3_which_of_them_are_beside_the_run() {
    for (arguments, beside) in [
        ("gfortran -c x.f90", [true, true]),
        ("gfortran -cpp -c x.f90", [false, true]),
        ("gfortran -x weird -c x.f90", [false, false]),
    ] {
        let mut plan = plan("x.f90", arguments, &KnowsNoFortran);
        for (closed_world, beside) in [false, true].into_iter().zip(beside) {
            plan.closed_world = closed_world;
            assert_eq!(plan.beside().count(), usize::from(beside), "{arguments} {closed_world}");
        }
    }
}
