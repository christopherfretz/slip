use super::super::compare::Text;
use super::super::tests::{scratch, write};
use super::*;

fn digests(before: &str, after: &str) -> (Digest, Digest) {
    let digest = |text: &str| slip_model::relaxed::text_digest(text.as_bytes());
    (digest(before), digest(after))
}

fn place(entity: &str) -> Place {
    Place { entity: entity.into(), part: 0, line: 0, ordinal: 0 }
}

/// The constant of `entity` in the source, which is that of `image` in the image.
fn slot(entity: &str, image: &str, [before, after]: [&str; 2]) -> Slot {
    Slot {
        place: place(entity),
        image: place(image),
        before: before.into(),
        after: after.into(),
        digests: Ok(digests(before, after)),
    }
}

fn found(slots: Vec<Slot>) -> Comparison {
    let verdict = if slots.is_empty() {
        Verdict::Equal
    } else {
        Verdict::Strings { texts: Vec::new(), movers: BTreeSet::new(), symbols: BTreeSet::new() }
    };
    Comparison {
        verdict,
        slots,
        entities: 1,
        moved: 0,
        type_names: BTreeSet::new(),
        pairs: BTreeMap::new(),
        rule: None,
    }
}

const S: &str = "legacy::f()";
const S_SPACED: &str = "legacy ::f()";
const A: &str = "acme::f()";
const B: &str = "acme ::f()";

/// WP-713 §4, conditions 1 and 2: verify accepted the pair of every slot, and it
/// accepted one text after for each text before, also where no slot has it.
#[test]
fn wp893_the_pairs_are_accepted_and_have_one_text_after() {
    let slots = [slot("f", "f", [S, A]), slot("g", "g", ["legacy::g()", "acme::g()"])];
    let f = digests(S, A);
    let g = digests("legacy::g()", "acme::g()");
    let of = |pairs: &[(Digest, Digest)]| of_texts(&slots, &pairs.iter().copied().collect());
    assert_eq!(of(&[f, g]), Ok(()));
    assert_eq!(of(&[f]), Err((Open::NoPair, &slots[1])));
    assert_eq!(of(&[(f.1, f.0), g]), Err((Open::NoPair, &slots[0])));
    assert_eq!(of(&[f, g, digests("legacy::g()", "::acme::g()")]), Err((Open::TwoWays, &slots[1])));
    let other = [digests("legacy::h()", A), digests("legacy::h()", "::acme::h()")];
    assert_eq!(of(&[f, g, other[0], other[1]]), Err((Open::TwoWays, &slots[0])));
    // Two texts that become one are no text printed two ways.
    assert_eq!(of(&[f, g, digests("::legacy::f()", A)]), Ok(()));
    let unread = [Slot { digests: Err("its bytes cannot be read back"), ..slots[0].clone() }];
    assert_eq!(of_texts(&unread, &[f].into()), Err((Open::NoPair, &unread[0])));
}

/// WP-713 §4, conditions 3 to 5, for one constant that changes.
#[test]
fn wp893_a_changed_constant_reacts_on_both_sides() {
    let slots = [slot("f", "f", [S, A])];
    let reacts = || found(vec![slot("f", "f", [S, S_SPACED])]);
    let still = || found(Vec::new());
    let image = |after| found(vec![slot("f", "f", [S, after])]);
    let of = |source: &Comparison, image: &Comparison| {
        of_spaces(&slots, source, image).map_err(|(open, slot)| {
            assert_eq!(slot, &slots[0]);
            open
        })
    };
    assert_eq!(of(&reacts(), &image(B)), Ok(()));
    assert_eq!(of(&still(), &image(B)), Err(Open::OneSide));
    assert_eq!(of(&reacts(), &image(A)), Err(Open::OneSide));
    assert_eq!(of(&still(), &image(A)), Err(Open::NotPrinted));
    // With the space the image has the text of the source.
    assert_eq!(of(&reacts(), &still()), Err(Open::AnotherConstant));
    let mut other = reacts();
    other.verdict = Verdict::Differs {
        first: "f".into(),
        why: String::new(),
        movers: BTreeSet::new(),
        symbols: ["f".into()].into(),
    };
    assert_eq!(of(&other, &image(B)), Err(Open::MoreThanTexts));
    assert_eq!(of(&reacts(), &other), Err(Open::MoreThanTexts));
    other.verdict = Verdict::NoAnswer {
        first: "f".into(),
        why: String::new(),
        movers: BTreeSet::new(),
        nameless: super::super::Nameless::new(),
        symbols: BTreeSet::new(),
    };
    assert_eq!(of(&reacts(), &other), Err(Open::MoreThanTexts));
}

/// WP-713 §4: the image with the space has another definition beside that of the
/// source (`spec/landed/migrate/WP-892.md` §4), so its text is not of the constant
/// that the image without it has there.
#[test]
fn wp893_two_images_with_another_constant_at_a_place_say_nothing() {
    let slots = [slot("f", "f", [S, A])];
    let source = found(vec![slot("f", "f", [S, S_SPACED])]);
    let image = found(vec![slot("f", "g", [S, B])]);
    let refused = Err((Open::AnotherConstant, &slots[0]));
    assert_eq!(of_spaces(&slots, &source, &image), refused);
    let two = found(vec![slot("f", "f", [S, B]), slot("f", "g", [S, B])]);
    assert_eq!(of_spaces(&slots, &source, &two), refused);
}

/// WP-713 §4, condition 4 is about every constant. One that the image leaves as it
/// is reacts on both sides if a macro prints it beside an argument that changes.
#[test]
fn wp893_a_constant_that_does_not_change_reacts_on_both_sides_or_on_none() {
    let slots = [slot("f", "f", [S, A])];
    let beside = ["1+2", "1 +2"];
    let source = found(vec![slot("f", "f", [S, S_SPACED]), slot("g", "g", beside)]);
    let image = found(vec![slot("f", "f", [S, B]), slot("g", "g", beside)]);
    assert_eq!(of_spaces(&slots, &source, &image), Ok(()));
    let one = Err((Open::OneSide, &slots[0]));
    let image = found(vec![slot("f", "f", [S, B])]);
    assert_eq!(of_spaces(&slots, &source, &image), one);
    let source = found(vec![slot("f", "f", [S, S_SPACED])]);
    let image = found(vec![slot("f", "f", [S, B]), slot("g", "g", beside)]);
    assert_eq!(of_spaces(&slots, &source, &image), one);
}

/// WP-713 §4: a text that changes with the space and has no slot says nothing about
/// the constant it is of, on either side.
#[test]
fn wp893_a_text_without_a_slot_in_a_comparison_with_spaces_is_refused() {
    let slots = [slot("f", "f", [S, A])];
    let with = |lost: bool, after: &str| {
        let mut found = found(vec![slot("f", "f", [S, after])]);
        let Verdict::Strings { texts, .. } = &mut found.verdict else { unreachable!() };
        if lost {
            let digests = Ok(digests("1+2", "1 +2"));
            texts.push(Text { user: None, before: "1+2".into(), after: "1 +2".into(), digests });
        }
        found
    };
    let ask = |[source, image]: [bool; 2]| {
        of_spaces(&slots, &with(source, S_SPACED), &with(image, B)).map_err(|(open, _)| open)
    };
    assert_eq!(ask([false, false]), Ok(()));
    assert_eq!(ask([true, false]), Err(Open::NoSlot));
    assert_eq!(ask([false, true]), Err(Open::NoSlot));
}

fn spaces(gaps: &[(&Path, u64, u64)]) -> Spaces {
    let gap = |path: &Path, offset| Gap { path: path.as_os_str().as_bytes().to_vec(), offset };
    Spaces::of(&gaps.iter().map(|(path, a, b)| (gap(path, *a), gap(path, *b))).collect())
}

/// WP-713 §4: each gap gets one space, also one that two arguments share, in the
/// source and in the image, whose file the image may leave as it is.
#[test]
fn wp893_every_gap_gets_one_space() {
    let dir = scratch("every-gap");
    let edited = write(&dir, "a.h", "S(ab::c) S(ab::d)");
    let left = write(&dir, "b.h", "1+2");
    let other = dir.join("c.h");
    let changed: Files =
        [(edited.clone(), b"S(x::c) S(x::d)".to_vec()), (other.clone(), b"n".to_vec())].into();
    let all = spaces(&[(&edited, 4, 3), (&edited, 13, 11), (&left, 1, 1), (&left, 1, 1)]);
    assert_eq!(all.check(&changed), Ok(()));
    let text = |files: &Files| -> Vec<(PathBuf, String)> {
        files.iter().map(|(p, b)| (p.clone(), String::from_utf8(b.clone()).unwrap())).collect()
    };
    let [source, image] = all.files(&changed).unwrap();
    let of_left = (left.clone(), "1 +2".to_owned());
    assert_eq!(text(&source), [(edited.clone(), "S(ab ::c) S(ab ::d)".into()), of_left.clone()]);
    let image_of = [(edited.clone(), "S(x ::c) S(x ::d)".into()), of_left, (other, "n".into())];
    assert_eq!(text(&image), image_of);
    // The image's file is shorter than the source's.
    let why = format!("its place is not in {}", edited.display());
    assert_eq!(spaces(&[(&edited, 4, 15)]).check(&changed), Err(why.clone()));
    assert_eq!(spaces(&[(&edited, 17, 3)]).check(&changed), Err(why));
    assert_eq!(spaces(&[(&edited, 16, 14)]).check(&changed), Ok(()));
}

/// A reader shares the trees of all only if no space there is of another reader's
/// argument, in a file that it reads.
#[test]
fn wp893_a_reader_shares_only_its_own_spaces() {
    let [a, b] = ["/a.h", "/b.h"].map(Path::new);
    let own = spaces(&[(a, 1, 1)]);
    let mut all = own.clone();
    all.add(&spaces(&[(b, 2, 2)]));
    let files = |files: &[&Path]| files.iter().map(|f| (*f).to_owned()).collect();
    assert!(all.only(&own, &files(&[a])));
    assert!(!all.only(&own, &files(&[a, b])));
    all.add(&spaces(&[(a, 1, 5)]));
    assert!(!all.only(&own, &files(&[a])));
}
