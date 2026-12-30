//! Section 61 (`spelling_answers`) of a verify shard
//! (`spec/landed/migrate/WP-985.md`): which spellings the front end gives for the
//! names that the image refutes.
//!
//! Present only when `phase == Verify` and the run asked for it, so a shard
//! without it reads as not asked and keeps its bytes.

use crate::json::Value;
use crate::spelling_answers::{
    Answer, Candidate, Refusal, RefusalWord, RefutedName, SiteFacts, SpellingAnswers, SpellingList,
    SpellingText, Word,
};
use crate::wire::{Decoder, Encoder};
use crate::{Phase, Status};

use super::common::{
    JResult, Result, dec_list, dec_opt, json_digest, json_opt, json_uv, malformed, object,
    read_bool, read_digest, read_list, read_opt, read_record, read_str, read_uv,
};
use super::{At, MESSAGE_MAX};

/// Section 61 (`spec/model.md` §8).
pub(super) const ID: u64 = 61;

/// Where a section 61 invariant is violated.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loc {
    Section,
    Name(usize),
}

impl Loc {
    pub(super) fn path(self) -> String {
        const S: &str = "sections.spelling_answers";
        match self {
            Loc::Section => S.to_owned(),
            Loc::Name(i) => format!("{S}.names[{i}]"),
        }
    }
}

/// Section 61's invariants, with the phase and the status of the shard.
pub(super) fn violation(
    x: &SpellingAnswers,
    phase: Phase,
    status: Status,
) -> Option<(Loc, &'static str)> {
    if phase != Phase::Verify {
        let what = "a spelling_answers section in a shard whose phase is not verify";
        return Some((Loc::Section, what));
    }
    if !matches!(status, Status::Ok | Status::Diagnosed) {
        let what = "a spelling_answers section in a shard whose status is not ok or diagnosed";
        return Some((Loc::Section, what));
    }
    if x.failed.len() > MESSAGE_MAX {
        return Some((Loc::Section, "why no name was asked is longer than 4096 bytes"));
    }
    if !x.failed.is_empty() && !x.names.is_empty() {
        return Some((Loc::Section, "an image that was not asked has answers"));
    }
    if status == Status::Ok && x.unanswered != 0 {
        return Some((Loc::Section, "unanswered obligations of an image without errors"));
    }
    x.names.iter().enumerate().find_map(|(i, name)| {
        let what = if i > 0 && x.names[i - 1].index >= name.index {
            "the answers are not strictly ascending by index"
        } else if name.name.len() > MESSAGE_MAX {
            "the name an answer found is longer than 4096 bytes"
        } else if name.diagnosed != (status == Status::Diagnosed) {
            "an answer is of a diagnosed image exactly if the shard is"
        } else {
            answer_violation(&name.answer)?
        };
        Some((Loc::Name(i), what))
    })
}

fn answer_violation(answer: &Answer) -> Option<&'static str> {
    match answer {
        Answer::Listed(list) if list.candidates.is_empty() => Some("a list of no spelling"),
        Answer::Listed(SpellingList { written: Some((lo, hi)), .. }) if lo > hi => {
            Some("the text in front of a name ends before it starts")
        }
        Answer::Refused(r) if r.word != RefusalWord::NoCandidate && !r.disproofs.is_empty() => {
            Some("disproofs beside another word than NoCandidate")
        }
        Answer::Failed(why) if why.is_empty() || why.len() > MESSAGE_MAX => {
            Some("why there is no answer is empty or longer than 4096 bytes")
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Binary

fn enc_word<W: Word>(e: &mut Encoder, word: W) {
    let code = W::ALL.iter().position(|w| *w == word);
    e.count(code.unwrap_or_else(|| unreachable!("a word that is not in its list")));
}

fn dec_word<W: Word>(d: &mut Decoder<'_>) -> Result<W> {
    let at = d.offset();
    let word = usize::try_from(d.uv()?).ok().and_then(|code| W::ALL.get(code));
    word.copied().ok_or_else(|| malformed(at, "unlisted word of a spelling answer"))
}

fn dec_bool(d: &mut Decoder<'_>) -> Result<bool> {
    let at = d.offset();
    match d.u8()? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(malformed(at, "bool is not 0 or 1")),
    }
}

pub(super) fn encode(e: &mut Encoder, x: &SpellingAnswers) {
    e.str(&x.failed).uv(x.unanswered).count(x.names.len());
    for n in &x.names {
        e.uv(n.index);
        match &n.found {
            None => e.u8(0),
            Some(key) => e.u8(1).digest(key),
        };
        e.str(&n.name).bool(n.diagnosed);
        match &n.answer {
            Answer::NotAsked(why) => {
                e.u8(0);
                enc_word(e, *why);
            }
            Answer::Listed(list) => {
                match list.written {
                    None => e.u8(1),
                    Some((lo, hi)) => e.u8(4).uv(lo).uv(hi),
                };
                encode_list(e, list);
            }
            Answer::Refused(refusal) => {
                e.u8(2);
                enc_word(e, refusal.word);
                e.count(refusal.disproofs.len());
                for (text, why) in &refusal.disproofs {
                    encode_text(e, text);
                    enc_word(e, *why);
                }
            }
            Answer::Failed(why) => {
                e.u8(3).str(why);
            }
        }
    }
}

fn encode_list(e: &mut Encoder, list: &SpellingList) {
    let SiteFacts {
        role,
        class,
        calibration,
        written_rooted,
        written_components,
        in_macro_argument,
        selection_at_instantiation,
        unit_has_errors,
    } = list.site;
    enc_word(e, role);
    enc_word(e, class);
    enc_word(e, calibration);
    e.bool(written_rooted).u8(written_components).bool(in_macro_argument);
    e.bool(selection_at_instantiation).bool(unit_has_errors);
    e.count(list.candidates.len());
    for c in &list.candidates {
        encode_text(e, &c.text);
        e.bool(c.as_written);
        enc_word(e, c.decided);
        enc_word(e, c.proved);
        enc_word(e, c.via);
        enc_word(e, c.adl);
        enc_word(e, c.several_scopes);
        enc_word(e, c.glues);
    }
}

fn encode_text(e: &mut Encoder, text: &SpellingText) {
    e.u8(text.replaced).bool(text.rooted).count(text.components.len());
    for component in &text.components {
        e.str(component);
    }
}

/// File offsets of what a section 61 invariant can name.
#[derive(Debug, Default)]
pub(super) struct Offsets {
    section: usize,
    names: Vec<usize>,
}

impl Offsets {
    pub(super) fn of(&self, l: Loc) -> usize {
        match l {
            Loc::Section => self.section,
            Loc::Name(i) => self.names[i],
        }
    }
}

pub(super) fn decode(d: &mut Decoder<'_>) -> Result<(SpellingAnswers, Offsets)> {
    let mut at = Offsets { section: d.offset(), ..Offsets::default() };
    let x = SpellingAnswers {
        failed: d.str()?.to_owned(),
        unanswered: d.uv()?,
        names: dec_list(d, Some(&mut at.names), |d| {
            Ok(RefutedName {
                index: d.uv()?,
                found: dec_opt(d, Decoder::digest)?,
                name: d.str()?.to_owned(),
                diagnosed: dec_bool(d)?,
                answer: decode_answer(d)?,
            })
        })?,
    };
    Ok((x, at))
}

fn decode_answer(d: &mut Decoder<'_>) -> Result<Answer> {
    let at = d.offset();
    Ok(match d.u8()? {
        0 => Answer::NotAsked(dec_word(d)?),
        1 => Answer::Listed(decode_list(d, None)?),
        2 => Answer::Refused(Refusal {
            word: dec_word(d)?,
            disproofs: dec_list(d, None, |d| Ok((decode_text(d)?, dec_word(d)?)))?,
        }),
        3 => Answer::Failed(d.str()?.to_owned()),
        4 => {
            let written = Some((d.uv()?, d.uv()?));
            Answer::Listed(decode_list(d, written)?)
        }
        _ => return Err(malformed(at, "unlisted kind of a spelling answer")),
    })
}

fn decode_list(d: &mut Decoder<'_>, written: Option<(u64, u64)>) -> Result<SpellingList> {
    Ok(SpellingList {
        site: SiteFacts {
            role: dec_word(d)?,
            class: dec_word(d)?,
            calibration: dec_word(d)?,
            written_rooted: dec_bool(d)?,
            written_components: d.u8()?,
            in_macro_argument: dec_bool(d)?,
            selection_at_instantiation: dec_bool(d)?,
            unit_has_errors: dec_bool(d)?,
        },
        written,
        candidates: dec_list(d, None, |d| {
            Ok(Candidate {
                text: decode_text(d)?,
                as_written: dec_bool(d)?,
                decided: dec_word(d)?,
                proved: dec_word(d)?,
                via: dec_word(d)?,
                adl: dec_word(d)?,
                several_scopes: dec_word(d)?,
                glues: dec_word(d)?,
            })
        })?,
    })
}

fn decode_text(d: &mut Decoder<'_>) -> Result<SpellingText> {
    Ok(SpellingText {
        replaced: d.u8()?,
        rooted: dec_bool(d)?,
        components: dec_list(d, None, |d| Ok(d.str()?.to_owned()))?,
    })
}

// ---------------------------------------------------------------------------
// JSON

const NAME: [&str; 5] = ["index", "found", "name", "diagnosed", "answer"];
const ANSWER: [&str; 5] = ["not_asked", "listed", "refused", "failed", "listed_at"];
const LISTED_AT: [&str; 3] = ["lo", "hi", "list"];
const LIST: [&str; 9] = [
    "role",
    "class",
    "calibration",
    "written_rooted",
    "written_components",
    "in_macro_argument",
    "selection_at_instantiation",
    "unit_has_errors",
    "candidates",
];
const TEXT: [&str; 3] = ["replaced", "rooted", "components"];
const CANDIDATE: [&str; 8] =
    ["text", "as_written", "decided", "proved", "via", "adl", "several_scopes", "glues"];

fn json_word<W: Word>(word: W) -> Value {
    Value::Str(word.word().to_owned())
}

fn read_word<W: Word>(v: &Value, at: &At<'_>) -> JResult<W> {
    let text = read_str(v, at)?;
    let word = W::ALL.iter().find(|w| w.word() == text);
    word.copied().ok_or_else(|| at.error("not a word of a spelling answer"))
}

fn read_byte(v: &Value, at: &At<'_>) -> JResult<u8> {
    u8::try_from(read_uv(v, at)?).map_err(|_| at.error("a number of components above 255"))
}

pub(super) fn render(x: &SpellingAnswers) -> Value {
    let name = |n: &RefutedName| {
        let values = [
            json_uv(n.index),
            json_opt(n.found.as_ref(), json_digest),
            Value::Str(n.name.clone()),
            Value::Bool(n.diagnosed),
            render_answer(&n.answer),
        ];
        object(NAME.into_iter().zip(values).collect())
    };
    object(vec![
        ("failed", Value::Str(x.failed.clone())),
        ("unanswered", json_uv(x.unanswered)),
        ("names", Value::Array(x.names.iter().map(name).collect())),
    ])
}

/// An object with one member, whose name is the kind of the answer.
fn render_answer(answer: &Answer) -> Value {
    let (kind, value) = match answer {
        Answer::NotAsked(why) => (0, json_word(*why)),
        Answer::Listed(list) => match list.written {
            None => (1, render_list(list)),
            Some((lo, hi)) => {
                let values = [json_uv(lo), json_uv(hi), render_list(list)];
                (4, object(LISTED_AT.into_iter().zip(values).collect()))
            }
        },
        Answer::Refused(refusal) => {
            let disproof = |(text, why): &(SpellingText, _)| {
                object(vec![("text", render_text(text)), ("why", json_word(*why))])
            };
            let disproofs = refusal.disproofs.iter().map(disproof).collect();
            let word = ("word", json_word(refusal.word));
            (2, object(vec![word, ("disproofs", Value::Array(disproofs))]))
        }
        Answer::Failed(why) => (3, Value::Str(why.clone())),
    };
    object(vec![(ANSWER[kind], value)])
}

fn render_list(list: &SpellingList) -> Value {
    let s = &list.site;
    let candidate = |c: &Candidate| {
        let values = [
            render_text(&c.text),
            Value::Bool(c.as_written),
            json_word(c.decided),
            json_word(c.proved),
            json_word(c.via),
            json_word(c.adl),
            json_word(c.several_scopes),
            json_word(c.glues),
        ];
        object(CANDIDATE.into_iter().zip(values).collect())
    };
    let values = [
        json_word(s.role),
        json_word(s.class),
        json_word(s.calibration),
        Value::Bool(s.written_rooted),
        json_uv(s.written_components.into()),
        Value::Bool(s.in_macro_argument),
        Value::Bool(s.selection_at_instantiation),
        Value::Bool(s.unit_has_errors),
        Value::Array(list.candidates.iter().map(candidate).collect()),
    ];
    object(LIST.into_iter().zip(values).collect())
}

fn render_text(text: &SpellingText) -> Value {
    let components = text.components.iter().cloned().map(Value::Str).collect();
    let values =
        [json_uv(text.replaced.into()), Value::Bool(text.rooted), Value::Array(components)];
    object(TEXT.into_iter().zip(values).collect())
}

pub(super) fn read(v: &Value, at: &At<'_>) -> JResult<SpellingAnswers> {
    let [failed, unanswered, names] = read_record(v, at, ["failed", "unanswered", "names"])?;
    Ok(SpellingAnswers {
        failed: read_str(failed, &at.key("failed"))?.to_owned(),
        unanswered: read_uv(unanswered, &at.key("unanswered"))?,
        names: read_list(names, &at.key("names"), |v, at| {
            let [index, found, name, diagnosed, answer] = read_record(v, at, NAME)?;
            Ok(RefutedName {
                index: read_uv(index, &at.key("index"))?,
                found: read_opt(found, &at.key("found"), read_digest)?,
                name: read_str(name, &at.key("name"))?.to_owned(),
                diagnosed: read_bool(diagnosed, &at.key("diagnosed"))?,
                answer: read_answer(answer, &at.key("answer"))?,
            })
        })?,
    })
}

fn read_answer(v: &Value, at: &At<'_>) -> JResult<Answer> {
    let one = match v {
        Value::Object(members) => match &members[..] {
            [(kind, _)] => ANSWER.into_iter().position(|name| name == kind),
            _ => None,
        },
        _ => None,
    };
    let Some(kind) = one else {
        return Err(
            at.error("expected one of `not_asked`, `listed`, `refused`, `failed` or `listed_at`")
        );
    };
    let [of] = read_record(v, at, [ANSWER[kind]])?;
    let at = &at.key(ANSWER[kind]);
    Ok(match kind {
        0 => Answer::NotAsked(read_word(of, at)?),
        1 => Answer::Listed(read_spelling_list(of, at, None)?),
        2 => {
            let [word, disproofs] = read_record(of, at, ["word", "disproofs"])?;
            Answer::Refused(Refusal {
                word: read_word(word, &at.key("word"))?,
                disproofs: read_list(disproofs, &at.key("disproofs"), |v, at| {
                    let [text, why] = read_record(v, at, ["text", "why"])?;
                    Ok((read_text(text, &at.key("text"))?, read_word(why, &at.key("why"))?))
                })?,
            })
        }
        3 => Answer::Failed(read_str(of, at)?.to_owned()),
        _ => {
            let [lo, hi, list] = read_record(of, at, LISTED_AT)?;
            let written = (read_uv(lo, &at.key("lo"))?, read_uv(hi, &at.key("hi"))?);
            Answer::Listed(read_spelling_list(list, &at.key("list"), Some(written))?)
        }
    })
}

fn read_spelling_list(
    v: &Value,
    at: &At<'_>,
    written: Option<(u64, u64)>,
) -> JResult<SpellingList> {
    let [role, class, calibration, rooted, components, argument, late, errors, candidates] =
        read_record(v, at, LIST)?;
    Ok(SpellingList {
        site: SiteFacts {
            role: read_word(role, &at.key(LIST[0]))?,
            class: read_word(class, &at.key(LIST[1]))?,
            calibration: read_word(calibration, &at.key(LIST[2]))?,
            written_rooted: read_bool(rooted, &at.key(LIST[3]))?,
            written_components: read_byte(components, &at.key(LIST[4]))?,
            in_macro_argument: read_bool(argument, &at.key(LIST[5]))?,
            selection_at_instantiation: read_bool(late, &at.key(LIST[6]))?,
            unit_has_errors: read_bool(errors, &at.key(LIST[7]))?,
        },
        written,
        candidates: read_list(candidates, &at.key(LIST[8]), |v, at| {
            let [text, as_written, decided, proved, via, adl, scopes, glues] =
                read_record(v, at, CANDIDATE)?;
            Ok(Candidate {
                text: read_text(text, &at.key(CANDIDATE[0]))?,
                as_written: read_bool(as_written, &at.key(CANDIDATE[1]))?,
                decided: read_word(decided, &at.key(CANDIDATE[2]))?,
                proved: read_word(proved, &at.key(CANDIDATE[3]))?,
                via: read_word(via, &at.key(CANDIDATE[4]))?,
                adl: read_word(adl, &at.key(CANDIDATE[5]))?,
                several_scopes: read_word(scopes, &at.key(CANDIDATE[6]))?,
                glues: read_word(glues, &at.key(CANDIDATE[7]))?,
            })
        })?,
    })
}

fn read_text(v: &Value, at: &At<'_>) -> JResult<SpellingText> {
    let [replaced, rooted, components] = read_record(v, at, TEXT)?;
    Ok(SpellingText {
        replaced: read_byte(replaced, &at.key(TEXT[0]))?,
        rooted: read_bool(rooted, &at.key(TEXT[1]))?,
        components: read_list(components, &at.key(TEXT[2]), |v, at| {
            Ok(read_str(v, at)?.to_owned())
        })?,
    })
}
