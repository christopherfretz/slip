//! Section 61 (`spelling_answers`) of a verify shard (`spec/model.md` §8.17,
//! WP-985): round trips, the written forms, and what a reader refuses.

use slip_model::agreement::Binding;
use slip_model::container::{Reader, Writer};
use slip_model::digests::{Digests, SCHEME, tu_digest};
use slip_model::formats::{MESSAGE_MAX, dump, undump};
use slip_model::json::{self, Value};
use slip_model::names::Names;
use slip_model::spelling_answers::{
    AdlChange, Answer, Calibration, Candidate, Decided, Disproof, Glue, NotAsked, Proved, Refusal,
    RefusalWord, RefutedName, SeveralScopes, SiteClass, SiteFacts, SiteRole, SpellingAnswers,
    SpellingList, SpellingText, Via, Word,
};
use slip_model::verdict::{Verdict, VerdictKind};
use slip_model::wire::{Encoder, ErrorKind};
use slip_model::{Digest, Outcome, Phase, Shard, Status};

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

fn verified() -> Shard {
    Shard {
        observer: d(0x01),
        phase: Phase::Verify,
        round: 1,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: Some(Vec::new()),
        digests: Some(Digests {
            scheme: SCHEME,
            tu: tu_digest(&[]),
            groups: Vec::new(),
            alt: None,
        }),
        names: Some(Names { units: Vec::new(), notes: Vec::new() }),
        binding: Some(Binding { overlay: None, declared: d(0x02), pre: 0 }),
        verdict: Some(Verdict {
            kind: VerdictKind::Verified,
            pre: d(0x10),
            rules: d(0x20),
            reason: String::new(),
            only_pre: 0,
            only_post: 0,
            used: Vec::new(),
            total: 0,
            findings: Vec::new(),
        }),
        counters: Vec::new(),
        edits: None,
        rule_use: None,
        spellings: None,
        negatives: None,
        found: None,
        rebuilt_use: None,
        surplus: None,
        existing_use: None,
        ownership: None,
        token_use: None,
        token_homes: None,
        watched_rows: None,
        facts: None,
        consulted: None,
        relaxed: None,
        owned_lists: None,
        ownership_pending: None,
        pending_sites: None,
        differing_rows: None,
        outcome_digest: None,
        spelling_answers: None,
        symbols: None,
        pins: None,
        cmdline_skipped: None,
        read_only_cuts: None,
        made_by: None,
        by_outcome: None,
        causes: None,
        blame: None,
        one_sided_derived: None,
        uncovered: None,
        fresh_name: None,
        fresh_names: None,
        line_edits: None,
        base_image: None,
    }
}

fn with(x: SpellingAnswers) -> Shard {
    Shard { spelling_answers: Some(x), ..verified() }
}

/// The shard of an image with errors.
fn diagnosed(x: SpellingAnswers) -> Shard {
    let outcome =
        Outcome { status: Status::Diagnosed, errors: 1, warnings: 0, message: "no".to_owned() };
    Shard { outcome, digests: None, names: None, verdict: None, ..with(x) }
}

fn text(replaced: u8, rooted: bool, components: &[&str]) -> SpellingText {
    let components = components.iter().map(|c| (*c).to_owned()).collect();
    SpellingText { replaced, rooted, components }
}

fn candidate(text: SpellingText) -> Candidate {
    Candidate {
        text,
        as_written: false,
        decided: Decided::Binds,
        proved: Proved::Entity,
        via: Via::Direct,
        adl: AdlChange::Same,
        several_scopes: SeveralScopes::NotComputed,
        glues: Glue::No,
    }
}

const SITE: SiteFacts = SiteFacts {
    role: SiteRole::Expr,
    class: SiteClass::Call,
    calibration: Calibration::Agrees,
    written_rooted: false,
    written_components: 0,
    in_macro_argument: false,
    selection_at_instantiation: false,
    unit_has_errors: false,
};

fn name(index: u64, answer: Answer) -> RefutedName {
    RefutedName { index, found: Some(d(7)), name: "a::f".into(), diagnosed: false, answer }
}

fn names(answers: Vec<Answer>) -> SpellingAnswers {
    let names = (1..).zip(answers).map(|(i, answer)| name(i, answer)).collect();
    SpellingAnswers { names, ..SpellingAnswers::default() }
}

/// Each word of each list once or more, and each kind of answer.
fn every_form() -> SpellingAnswers {
    fn at<W: Word>(i: usize) -> W {
        W::ALL[i % W::ALL.len()]
    }
    let mut answers: Vec<_> = NotAsked::ALL.iter().map(|w| Answer::NotAsked(*w)).collect();
    answers.push(Answer::Failed("panicked: x".into()));
    let tried = vec![
        (text(1, true, &["b", "a"]), Disproof::FoundNothing),
        (text(0, false, &[]), Disproof::FoundAnotherEntity),
        (text(255, false, &["a"]), Disproof::Ambiguous),
        (text(0, true, &["a"]), Disproof::WrongKind),
    ];
    answers.extend(RefusalWord::ALL.iter().map(|&word| {
        let disproofs = if word == RefusalWord::NoCandidate { tried.clone() } else { Vec::new() };
        Answer::Refused(Refusal { word, disproofs })
    }));
    answers.extend((0..SiteRole::ALL.len()).map(|i| {
        let site = SiteFacts {
            role: at(i),
            class: at(i),
            calibration: at(i),
            written_rooted: i.is_multiple_of(2),
            written_components: i as u8,
            in_macro_argument: i.is_multiple_of(3),
            selection_at_instantiation: i.is_multiple_of(5),
            unit_has_errors: i.is_multiple_of(7),
        };
        let of = |j: usize| Candidate {
            as_written: j.is_multiple_of(2),
            decided: at(j),
            proved: at(j),
            via: at(j),
            adl: at(j),
            several_scopes: at(j),
            glues: at(j / 2),
            ..candidate(text(j as u8, j % 2 == 1, &["n"][..j % 2]))
        };
        let written = [None, Some((i as u64, 300)), Some((7, 7))][i % 3];
        Answer::Listed(SpellingList { site, written, candidates: (i..=2 * i).map(of).collect() })
    }));
    let mut all = names(answers);
    all.names[0].found = None;
    all.names[0].name.clear();
    all
}

fn code<W: Word>(word: W) -> u64 {
    W::ALL.iter().position(|w| *w == word).unwrap() as u64
}

/// The payload as the spec writes it, by a writer of its own.
fn payload(x: &SpellingAnswers) -> Vec<u8> {
    fn text(e: &mut Encoder, t: &SpellingText) {
        e.u8(t.replaced).u8(t.rooted.into()).count(t.components.len());
        for part in &t.components {
            e.str(part);
        }
    }
    let mut e = Encoder::new();
    e.str(&x.failed).uv(x.unanswered).count(x.names.len());
    for n in &x.names {
        e.uv(n.index);
        match &n.found {
            None => e.u8(0),
            Some(key) => e.u8(1).digest(key),
        };
        e.str(&n.name).u8(n.diagnosed.into());
        match &n.answer {
            Answer::NotAsked(why) => {
                e.u8(0).uv(code(*why));
            }
            Answer::Listed(SpellingList { site: s, written, candidates }) => {
                match written {
                    None => e.u8(1),
                    Some((lo, hi)) => e.u8(4).uv(*lo).uv(*hi),
                };
                e.uv(code(s.role)).uv(code(s.class)).uv(code(s.calibration));
                e.u8(s.written_rooted.into()).u8(s.written_components);
                e.u8(s.in_macro_argument.into()).u8(s.selection_at_instantiation.into());
                e.u8(s.unit_has_errors.into()).count(candidates.len());
                for c in candidates {
                    text(&mut e, &c.text);
                    e.u8(c.as_written.into()).uv(code(c.decided)).uv(code(c.proved));
                    e.uv(code(c.via)).uv(code(c.adl)).uv(code(c.several_scopes));
                    e.uv(code(c.glues));
                }
            }
            Answer::Refused(r) => {
                e.u8(2).uv(code(r.word)).count(r.disproofs.len());
                for (t, why) in &r.disproofs {
                    text(&mut e, t);
                    e.uv(code(*why));
                }
            }
            Answer::Failed(why) => {
                e.u8(3).str(why);
            }
        }
    }
    e.as_bytes().to_vec()
}

fn json_text(x: &SpellingAnswers) -> String {
    let text = |t: &SpellingText| {
        format!(
            r#"{{"replaced":{},"rooted":{},"components":{:?}}}"#,
            t.replaced, t.rooted, t.components
        )
    };
    let candidate = |c: &Candidate| {
        format!(
            r#"{{"text":{},"as_written":{},"decided":"{}","proved":"{}","via":"{}","adl":"{}","several_scopes":"{}","glues":"{}"}}"#,
            text(&c.text),
            c.as_written,
            c.decided.word(),
            c.proved.word(),
            c.via.word(),
            c.adl.word(),
            c.several_scopes.word(),
            c.glues.word()
        )
    };
    let answer = |answer: &Answer| match answer {
        Answer::NotAsked(why) => format!(r#"{{"not_asked":"{}"}}"#, why.word()),
        Answer::Failed(why) => format!(r#"{{"failed":"{why}"}}"#),
        Answer::Refused(r) => {
            let tried = r
                .disproofs
                .iter()
                .map(|(t, why)| format!(r#"{{"text":{},"why":"{}"}}"#, text(t), why.word()));
            let tried: Vec<_> = tried.collect();
            let word = r.word.word();
            format!(r#"{{"refused":{{"word":"{word}","disproofs":[{}]}}}}"#, tried.join(","))
        }
        Answer::Listed(SpellingList { site: s, written, candidates }) => {
            let all: Vec<_> = candidates.iter().map(candidate).collect();
            let list = format!(
                r#"{{"role":"{}","class":"{}","calibration":"{}","written_rooted":{},"written_components":{},"in_macro_argument":{},"selection_at_instantiation":{},"unit_has_errors":{},"candidates":[{}]}}"#,
                s.role.word(),
                s.class.word(),
                s.calibration.word(),
                s.written_rooted,
                s.written_components,
                s.in_macro_argument,
                s.selection_at_instantiation,
                s.unit_has_errors,
                all.join(",")
            );
            match written {
                None => format!(r#"{{"listed":{list}}}"#),
                Some((lo, hi)) => {
                    format!(r#"{{"listed_at":{{"lo":{lo},"hi":{hi},"list":{list}}}}}"#)
                }
            }
        }
    };
    let name = |n: &RefutedName| {
        let found = n.found.map_or_else(|| "null".into(), |key| format!("\"{key}\""));
        format!(
            r#"{{"index":{},"found":{found},"name":"{}","diagnosed":{},"answer":{}}}"#,
            n.index,
            n.name,
            n.diagnosed,
            answer(&n.answer)
        )
    };
    let all: Vec<_> = x.names.iter().map(name).collect();
    format!(
        r#"{{"failed":"{}","unanswered":{},"names":[{}]}}"#,
        x.failed,
        x.unanswered,
        all.join(",")
    )
}

/// `s` in both forms, its section written by this file and not by the crate.
fn spliced(s: &Shard) -> (Vec<u8>, Value) {
    let mut base = s.clone();
    let x = base.spelling_answers.take().expect("the section");
    base.validate().expect("the shard without the section is valid");
    let bytes = base.to_bytes();
    let reader = Reader::open(&bytes, Shard::KIND, Shard::VERSION).expect("open");
    let mut w = Writer::new(Shard::KIND, Shard::VERSION);
    for id in reader.ids() {
        w.section(id, reader.section(id).unwrap());
    }
    w.section(61, &payload(&x));
    let mut form = base.to_json();
    let Value::Object(top) = &mut form else { unreachable!() };
    let sections = top.iter_mut().find(|(name, _)| name == "sections").unwrap();
    let Value::Object(sections) = &mut sections.1 else { unreachable!() };
    let x = json::parse(json_text(&x).as_bytes()).expect("the text of the section");
    sections.push(("spelling_answers".to_owned(), x));
    (w.finish(), form)
}

fn round_trip(s: &Shard) {
    s.validate().expect("valid shard");
    let bytes = s.to_bytes();
    assert_eq!(&Shard::from_bytes(&bytes).expect("the bytes"), s);
    assert_eq!(&Shard::from_json(&s.to_json()).expect("the JSON"), s);
    let text = dump(&bytes).expect("dump");
    assert_eq!(undump(&json::parse(text.as_bytes()).unwrap()).expect("undump"), bytes);
}

/// Refused with `what` at `path`: by the check, by the reader of the bytes and
/// by that of the JSON.
fn refused(s: &Shard, path: &str, what: &str) {
    let said = s.validate().expect_err("the check");
    assert!(said.contains(path) && said.contains(what), "{said}");
    let (bytes, form) = spliced(s);
    let said = Shard::from_bytes(&bytes).expect_err("the bytes");
    assert_eq!(said.kind, ErrorKind::Malformed, "{said:?}");
    assert!(said.what.contains(what), "{said:?}");
    let said = Shard::from_json(&form).expect_err("the JSON");
    assert_eq!(said.path, path);
    assert!(said.message.contains(what), "{said:?}");
}

const SECTION: &str = "sections.spelling_answers";

#[test]
fn wp985_every_form_round_trips() {
    round_trip(&with(every_form()));
    round_trip(&with(SpellingAnswers::default()));
    let mut x = SpellingAnswers { unanswered: 2, ..every_form() };
    x.names.iter_mut().for_each(|name| name.diagnosed = true);
    round_trip(&diagnosed(x));
    round_trip(&diagnosed(SpellingAnswers { failed: "no unit".into(), ..Default::default() }));
}

/// The forms spliced below are the ones that the crate writes.
#[test]
fn wp985_the_written_forms_are_those_of_the_spec() {
    let s = with(every_form());
    let (bytes, form) = spliced(&s);
    assert_eq!(s.to_bytes(), bytes);
    assert_eq!(Shard::from_json(&form).expect("the JSON"), s);
}

/// A shard without the section reads as not asked, and one that was asked and
/// refutes nothing has it.
#[test]
fn wp985_a_shard_without_the_section_was_not_asked() {
    let s = verified();
    round_trip(&s);
    let bytes = s.to_bytes();
    let reader = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    assert!(reader.section(61).is_none());
    let asked = with(SpellingAnswers::default());
    assert_eq!(
        Shard::from_bytes(&asked.to_bytes()).unwrap().spelling_answers,
        asked.spelling_answers
    );
    assert_eq!(with(every_form()).digests, s.digests);
}

#[test]
fn wp985_a_shard_that_was_not_asked_can_have_none() {
    let s = Shard { phase: Phase::Map, binding: None, verdict: None, ..with(every_form()) };
    refused(&s, SECTION, "phase is not verify");
}

#[test]
fn wp985_what_does_not_fit_is_refused() {
    let not_asked = || Answer::NotAsked(NotAsked::NoRow);
    let long = "x".repeat(MESSAGE_MAX + 1);
    let first = "sections.spelling_answers.names[0]";
    let mut twice = names(vec![not_asked(), not_asked()]);
    twice.names[1].index = 1;
    refused(&with(twice), "sections.spelling_answers.names[1]", "not strictly ascending");
    let mut named = names(vec![not_asked()]);
    named.names[0].name.clone_from(&long);
    refused(&with(named), first, "longer than 4096");
    refused(&diagnosed(names(vec![not_asked()])), first, "exactly if the shard is");
    let none = SpellingList { site: SITE, written: None, candidates: Vec::new() };
    refused(&with(names(vec![Answer::Listed(none.clone())])), first, "a list of no spelling");
    let candidates = vec![candidate(text(0, true, &[]))];
    let back = SpellingList { written: Some((8, 7)), candidates, ..none };
    refused(&with(names(vec![Answer::Listed(back)])), first, "ends before it starts");
    let tried = vec![(text(0, true, &[]), Disproof::FoundNothing)];
    let other = Refusal { word: RefusalWord::Ambiguous, disproofs: tried };
    refused(&with(names(vec![Answer::Refused(other)])), first, "another word than NoCandidate");
    for why in [String::new(), long.clone()] {
        refused(&with(names(vec![Answer::Failed(why)])), first, "why there is no answer");
    }
    let failed = |failed, of| SpellingAnswers { failed, ..names(of) };
    refused(&with(failed(long, Vec::new())), SECTION, "longer than 4096");
    refused(&with(failed("x".into(), vec![not_asked()])), SECTION, "has answers");
    let open = SpellingAnswers { unanswered: 1, ..SpellingAnswers::default() };
    refused(&with(open), SECTION, "an image without errors");
}

#[test]
fn wp985_a_word_that_is_not_listed_is_refused() {
    let s = with(names(vec![Answer::NotAsked(NotAsked::SetKey)]));
    let (bytes, form) = spliced(&s);
    let reader = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    let section = reader.section(61).unwrap();
    for (last, what) in [([0, 4], "unlisted word"), ([5, 0], "unlisted kind")] {
        let mut w = Writer::new(Shard::KIND, Shard::VERSION);
        for id in reader.ids().filter(|&id| id != 61) {
            w.section(id, reader.section(id).unwrap());
        }
        w.section(61, &[&section[..section.len() - 2], &last].concat());
        let said = Shard::from_bytes(&w.finish()).expect_err("the bytes");
        assert!(said.what.contains(what), "{said:?}");
    }
    let form = json::write_pretty(&form).unwrap().replace("\"set_key\"", "\"a_key\"");
    let said = Shard::from_json(&json::parse(form.as_bytes()).unwrap()).expect_err("the JSON");
    assert!(said.message.contains("not a word"), "{said:?}");
}
