use super::*;
use slip_model::overlay::{Content, OverlayFile, OverlaySpan};
use slip_model::spelling_answers::{
    AdlChange, Candidate, NotAsked, Refusal, RefusalWord, SeveralScopes, SiteClass, SiteFacts,
    SiteRole, Via,
};
use slip_reduce::ladder::{Base, Proposals, Range};

fn text(replaced: u8, rooted: bool, components: &[&str]) -> SpellingText {
    let components = components.iter().map(|part| (*part).to_owned()).collect();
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

/// A bare name at `lo` with the candidates of `texts`.
fn list(lo: u64, texts: &[SpellingText]) -> SpellingList {
    let site = SiteFacts {
        role: SiteRole::Expr,
        class: SiteClass::Call,
        calibration: Calibration::Agrees,
        written_rooted: false,
        written_components: 0,
        in_macro_argument: false,
        selection_at_instantiation: false,
        unit_has_errors: false,
    };
    let candidates = texts.iter().cloned().map(candidate).collect();
    SpellingList { site, written: Some((lo, lo)), candidates }
}

fn answers(all: Vec<Answer>) -> Answers {
    all.into_iter().zip(1..).map(|(answer, n)| ((Digest([n; 32]), 0), answer)).collect()
}

fn texts(of: std::result::Result<Vec<Offered>, &'static str>) -> Vec<SpellingText> {
    of.unwrap().into_iter().map(|of| of.text).collect()
}

fn paths(names: &[&str]) -> Vec<SpellingText> {
    names.iter().map(|name| text(0, false, &[name])).collect()
}

/// `spec/landed/migrate/WP-987.md` §2. The order is that of the least reader, and what
/// one reader does not list is no candidate.
#[test]
fn wp987_a_candidate_is_one_that_every_reader_lists() {
    let listed = |names: &[&str]| Answer::Listed(list(4, &paths(names)));
    let all = |of: Vec<Answer>| common(&answers(of));
    assert_eq!(texts(all(vec![listed(&["a", "b", "c"])])), paths(&["a", "b", "c"]));
    let both = all(vec![listed(&["a", "b", "c"]), listed(&["c", "x", "b"])]);
    assert_eq!(texts(both), paths(&["b", "c"]));
    assert_eq!(all(vec![listed(&["a"]), listed(&["b"])]), Err("no_common"));
    let rooted = Answer::Listed(list(4, &[text(0, true, &["a"])]));
    assert_eq!(all(vec![listed(&["a"]), rooted]), Err("no_common"));
    // The same text over other bytes is another write.
    let elsewhere = Answer::Listed(list(5, &paths(&["a"])));
    assert_eq!(all(vec![listed(&["a"]), elsewhere]), Err("no_common"));
    for without in [Answer::NotAsked(NotAsked::NoRow), Answer::Failed("x".into())] {
        assert_eq!(all(vec![listed(&["a"]), without]), Err("no_list"));
    }
}

/// `spec/landed/migrate/WP-987.md` §2. What the front end leaves open, what glues and
/// what replaces a part only is not usable. Any other flag leaves a candidate in.
#[test]
fn wp987_only_what_binds_and_replaces_the_whole_is_usable() {
    let with = |change: &dyn Fn(&mut SpellingList)| {
        let mut list = list(4, &paths(&["a"]));
        change(&mut list);
        common(&answers(vec![Answer::Listed(list)])).map(|all| all.len())
    };
    assert_eq!(with(&|_| ()), Ok(1));
    assert_eq!(with(&|l| l.candidates[0].decided = Decided::UndecidedView), Err("no_usable"));
    assert_eq!(with(&|l| l.candidates[0].glues = Glue::Yes), Err("no_usable"));
    assert_eq!(with(&|l| l.candidates[0].glues = Glue::NotChecked), Ok(1));
    assert_eq!(with(&|l| l.candidates[0].adl = AdlChange::Ends), Ok(1));
    assert_eq!(with(&|l| l.site.in_macro_argument = true), Ok(1));
    assert_eq!(with(&|l| l.site.calibration = Calibration::SkippedUnresolved), Ok(1));
    assert_eq!(with(&|l| l.candidates[0].text.replaced = 1), Err("no_usable"));
    // The range is empty exactly if nothing is written in front.
    assert_eq!(with(&|l| l.written = None), Err("no_range"));
    assert_eq!(with(&|l| l.written = Some((2, 4))), Err("no_range"));
    assert_eq!(with(&|l| l.site.written_rooted = true), Err("no_range"));
    let rooted = |l: &mut SpellingList| (l.site.written_rooted, l.written) = (true, Some((2, 4)));
    assert_eq!(with(&rooted), Ok(1));
}

/// `spec/model.md` §8.17: a root, and each component with `::` behind it.
#[test]
fn wp987_a_text_is_written_by_the_rule_of_the_section() {
    for (of, bytes) in [
        (text(0, false, &[]), ""),
        (text(0, true, &[]), "::"),
        (text(1, false, &["a"]), "a::"),
        (text(0, true, &["a", "b"]), "::a::b::"),
    ] {
        assert_eq!(written(&of), bytes.as_bytes());
    }
}

const FILE: &[u8] = b"/t.h";

/// The name `util::f` at 10, five bytes later in the image.
fn moved() -> (Overlay, Site) {
    let content = |size| Content { size, content: Digest([0; 32]) };
    let span = OverlaySpan { pre_lo: 5, pre_hi: 5, post_lo: 5, post_hi: 10 };
    let file =
        OverlayFile { path: FILE.to_vec(), pre: content(40), post: content(45), spans: vec![span] };
    let image = Overlay {
        edits: Digest([0; 32]),
        files: vec![file],
        spellings: vec![],
        heads: vec![],
        residue: vec![],
        spelling_roles: vec![],
    };
    (image, Site::Range(Range { path: FILE.to_vec(), lo: 10, hi: 17 }))
}

/// The text takes the place of what is in front of the name, and nothing else of the
/// site. A range that leaves the site gives nothing.
#[test]
fn wp987_a_text_replaces_the_range_and_nothing_else() {
    let (image, at) = moved();
    let bytes = |lo, hi| {
        let of = Offered {
            text: text(1, true, &["util"]),
            range: (lo, hi),
            said: (Calibration::Agrees, Proved::Entity),
        };
        replaced(&image, &at, b"util::f", &of).map(|text| String::from_utf8(text).unwrap())
    };
    assert_eq!(bytes(15, 21).as_deref(), Some("::util::f"));
    assert_eq!(bytes(15, 15).as_deref(), Some("::util::util::f"));
    assert_eq!((bytes(14, 21), bytes(15, 23)), (None, None));
}

/// `spec/landed/migrate/WP-987.md` §2: at most four texts at one place, each once, and
/// none where the ladder has left its base for another spelling.
#[test]
fn wp987_a_place_is_given_four_texts() {
    let (image, at) = moved();
    let mut proposals = Proposals::default();
    let other = Rung::replace(vec![Piece::Literal(b"other".to_vec())]);
    proposals.observe(at.clone(), &[Digest([1; 32])], Reason::None);
    proposals.add_late(at.clone(), [(1, other.clone())]);
    let mut ladders = proposals.reduce(|_, _| Base { rank: u32::MAX, start: false });
    let answers = answers(vec![Answer::Listed(list(15, &paths(&["a", "b", "c", "d", "e"])))]);
    let mut place = Place::default();
    for n in 0..TRIES {
        let next = next_texts(&ladders, &image, Some(&answers), &at, b"f", &mut place).unwrap();
        assert_eq!(next.len(), TRIES - n);
        place.given.push(next[0].clone());
        assert!(ladders.choose_late(&at, &next[0].rung));
        // The offsets of an image with a text are not those of the base.
        let stands = next_texts(&ladders, &image, None, &at, b"f", &mut place);
        assert_eq!(stands.map(|all| all.len()).unwrap_or_default(), TRIES - n - 1);
        ladders.undo(&at);
    }
    let end = next_texts(&ladders, &image, Some(&answers), &at, b"f", &mut place);
    assert_eq!(end.unwrap_err(), "tries");
    assert!(ladders.retry(&at, &other));
    let end = next_texts(&ladders, &image, Some(&answers), &at, b"f", &mut place);
    assert_eq!(end.unwrap_err(), "not_at_base");
}

/// `spec/landed/migrate/WP-987.md` §3: the front end's own word, and for a list whether a
/// text of it was tried at the place.
#[test]
fn wp987_the_words_say_what_came_of_an_answer() {
    let (_, at) = moved();
    let refused = |word| Answer::Refused(Refusal { word, disproofs: vec![] });
    let all = answers(vec![
        Answer::Listed(list(15, &paths(&["a"]))),
        refused(RefusalWord::MacroBody),
        refused(RefusalWord::MacroBody),
        Answer::NotAsked(NotAsked::SetKey),
        Answer::Failed("x".into()),
    ]);
    let mut front = FrontEnd::default();
    let words = |front: &FrontEnd, at| front.words(at, &all).into_iter().collect::<Vec<_>>();
    let none = ["MacroBody", "failed", "no_usable_candidate", "set_key"];
    assert_eq!(words(&front, None), none);
    front.places.insert(at.clone(), Place::default());
    assert_eq!(words(&front, Some(&at)), none);
    front.places.get_mut(&at).unwrap().given.push(given(b"a::f"));
    let tried = ["MacroBody", "candidates_refuted", "failed", "set_key"];
    assert_eq!(words(&front, Some(&at)), tried);
}

fn given(text: &[u8]) -> Text {
    Text {
        rung: Rung::replace(vec![Piece::Literal(text.to_vec())]),
        said: (Calibration::Agrees, Proved::Entity),
        proposed: true,
    }
}

/// `spec/landed/migrate/WP-987.md` §4. One text of a place is refuted by an image, one
/// stands in the last image, and of a third no image was judged. A text that no image
/// can hold is no proposal.
#[test]
fn wp987_each_proposed_text_is_counted_once() {
    let (_, at) = moved();
    let mut proposals = Proposals::default();
    proposals.observe(at.clone(), &[Digest([1; 32])], Reason::None);
    let mut ladders = proposals.reduce(|_, _| Base { rank: u32::MAX, start: false });
    let image = |n| protocol::ImageId { overlay: [n; 32], declared: [0; 32], plan: [0; 32] };
    let texts = [&b"a::f"[..], b"b::f", b"c::f"].map(given);
    let mut front = FrontEnd::default();
    let mut place = Place { given: texts.to_vec(), ..Place::default() };
    place.given.push(Text { proposed: false, ..given(b"d::f") });
    front.places.insert(at.clone(), place);
    for (n, text) in [(1, &texts[0]), (2, &texts[2]), (3, &texts[1])] {
        assert!(ladders.choose_late(&at, &text.rung));
        front.projected(image(n), &ladders);
    }
    front.judged.insert(image(1), BTreeSet::from([at.clone()]));
    front.judged.insert(image(3), BTreeSet::new());
    let p = Projection { ladders, ..Projection::default() };
    let count = |end: &Measured| {
        let mut uses = spelling_query::Uses::default();
        front.count(Some(end), &mut uses);
        let refuted = uses.refuted_by_calibration.clone();
        (uses.accepted, refuted.into_iter().collect::<Vec<_>>(), uses.unread)
    };
    let holds = super::super::tests::measured(&p, &[], &[]);
    assert_eq!(count(&holds), (1, vec![("Agrees", 1)], 1));
    // The last image has the text and refutes it: it is not accepted.
    front.judged.insert(image(3), BTreeSet::from([at.clone()]));
    let refuted = super::super::tests::measured(&p, std::slice::from_ref(&at), &[]);
    let mut uses = spelling_query::Uses::default();
    front.count(Some(&refuted), &mut uses);
    assert_eq!((uses.accepted, uses.unread), (0, 1));
    assert_eq!(uses.refuted_by_proved, BTreeMap::from([("Entity", 2)]));
}
