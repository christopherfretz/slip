//! `spec/landed/migrate/WP-1048.md`, what is held and what is asked again.
use super::super::encode_read;
use super::*;
use slip_model::{Command, FileRef, Language};

fn observer(n: u8) -> Observer {
    Observer {
        id: Digest([n; 32]),
        command: Command { directory: vec![], argv: vec![], env: vec![] },
        language: Language::Cxx,
        main: FileRef { path: vec![n], size: 0, content: Digest([0; 32]) },
        cost_hint: 0,
        origins: vec![],
    }
}

fn site(lo: u32) -> DefinitionSite {
    (b"/s/m.h".to_vec(), lo, lo + 1)
}

/// A call of the reading: the movements, and what each reader is asked in them.
type Call = (Vec<Vec<u8>>, Vec<(u8, Vec<(usize, usize)>)>);

/// The first bytes of what moves in an image, and each reader with its sites.
type Image<'a> = (&'a [u8], &'a [(u8, &'a [u32])]);

struct Table {
    held: Held,
    readers: Vec<Observer>,
    /// What the map read, by reader.
    inputs: BTreeMap<Digest, Option<Digest>>,
    /// What the reader reads now, if it is something else.
    now: Option<Digest>,
    calls: Vec<Call>,
}

impl Table {
    fn new() -> Self {
        let readers: Vec<_> = (0..3).map(observer).collect();
        let inputs = readers.iter().map(|o| (o.id, Some(Digest([100; 32])))).collect();
        Self { held: Held::default(), readers, inputs, now: None, calls: vec![] }
    }

    /// Asks for the images of these movements, each with the readers and their sites.
    /// The answer to a site names the movement, as a real one does.
    fn ask(&mut self, images: &[Image<'_>]) -> Vec<Vec<Read>> {
        let Self { held, readers, inputs, now, calls } = self;
        let question = |(live, asked): &Image<'_>| {
            let asked = asked.iter().map(|(reader, sites)| {
                (&readers[usize::from(*reader)], sites.iter().copied().map(site).collect())
            });
            Question {
                live: live.iter().map(|&n| Digest([n; 32])).collect(),
                wanted: Wanted::of(asked.collect()),
            }
        };
        let questions: Vec<_> = images.iter().map(question).collect();
        let read = |movements: Vec<BTreeSet<Digest>>, asked: &[(&Observer, Vec<Part>)]| {
            let sizes = asked.iter().map(|(reader, parts)| {
                (reader.id.0[0], parts.iter().map(|(n, sites)| (*n, sites.len())).collect())
            });
            let first = |live: &BTreeSet<Digest>| live.iter().map(|key| key.0[0]).collect();
            calls.push((movements.iter().map(first).collect(), sizes.collect()));
            let answer = |(reader, parts): &(&Observer, Vec<Part>)| {
                let part = |(n, sites): &Part| {
                    let key = |s: &DefinitionSite| (s.clone(), keys_id(&movements[*n]));
                    encode_read(&(vec![], Ok(sites.iter().map(key).collect())), sites)
                };
                let inputs = now.or(inputs[&reader.id]);
                Ok(Answer { inputs, parts: parts.iter().map(part).collect() })
            };
            Ok(asked.iter().map(answer).collect())
        };
        let answered = held.ask(readers, inputs, &questions, read).ok().unwrap();
        let of = |(question, answered): (&Question<'_>, Answered)| {
            let asked = question.wanted.asked.iter();
            asked.map(|(reader, sites)| answered.of(reader, sites).ok().unwrap()).collect()
        };
        questions.iter().zip(answered).map(of).collect()
    }
}

/// Sixteen images are one run of the pool with one parse of each reader, also if a
/// different unit stays in each of them. Those that ask the same are asked once.
#[test]
fn wp1048_the_images_of_a_batch_are_one_run() {
    let movers: Vec<[u8; 2]> = (0..16).map(|n| [n, 200]).collect();
    let asked: &[(u8, &[u32])] = &[(0, &[1, 2]), (2, &[5])];
    let mut table = Table::new();
    let images: Vec<_> = movers.iter().map(|live| (&live[..], asked)).collect();
    let together = table.ask(&images);
    let [(movements, readers)] = &table.calls[..] else { panic!("{:?}", table.calls) };
    assert_eq!(movements.len(), 16);
    let sizes = |sites| (0..16).map(|n| (n, sites)).collect::<Vec<_>>();
    assert_eq!(*readers, [(0, sizes(2)), (2, sizes(1))]);
    // One call for each image says the same.
    let mut single = Table::new();
    let one_by_one: Vec<_> = images.iter().flat_map(|image| single.ask(&[*image])).collect();
    assert_eq!(together, one_by_one);
    assert_eq!(single.calls.len(), 16);

    let mut table = Table::new();
    let same = table.ask(&[images[0]; 16]);
    assert_eq!(table.calls, [(vec![vec![0, 200]], vec![(0, vec![(0, 2)]), (2, vec![(0, 1)])])]);
    assert!(same.iter().all(|answers| *answers == same[0]));
}

/// Each part of the key: the reader, the movement, the sites and the inputs.
#[test]
fn wp1048_only_an_equal_question_is_held() {
    let mut table = Table::new();
    let first = table.ask(&[(&[1, 2], &[(0, &[1, 2])])]);
    assert_eq!(table.ask(&[(&[1, 2], &[(0, &[1, 2])])]), first);
    assert_eq!(table.calls.len(), 1, "it is held");
    let one =
        |live: &[u8], reader, sites| (vec![live.to_vec()], vec![(reader, vec![(0_usize, sites)])]);
    // Another movement has other keys at the same sites.
    let other = table.ask(&[(&[1], &[(0, &[1, 2])])]);
    assert_ne!(other, first);
    assert_eq!(table.calls[1..], [one(&[1], 0, 2)]);
    // Other sites, as many.
    table.ask(&[(&[1, 2], &[(0, &[1, 3])])]);
    assert_eq!(table.calls[2..], [one(&[1, 2], 0, 2)]);
    // Another reader. The one that is held is not read with it.
    table.ask(&[(&[1, 2], &[(0, &[1, 2]), (1, &[1, 2])])]);
    assert_eq!(table.calls[3..], [one(&[1, 2], 1, 2)]);
    // The map read other bytes, as with a plan of a later round.
    table.inputs.insert(table.readers[0].id, Some(Digest([101; 32])));
    table.ask(&[(&[1, 2], &[(0, &[1, 2])])]);
    assert_eq!(table.calls[4..], [one(&[1, 2], 0, 2)]);
}

/// A reader that did not read what its map read answers for this image alone, and so
/// does one without a map.
#[test]
fn wp1048_an_answer_for_other_bytes_is_not_held() {
    let image: &[Image<'_>] = &[(&[1], &[(0, &[1])])];
    let mut table = Table::new();
    table.now = Some(Digest([7; 32]));
    table.ask(image);
    table.now = None;
    table.ask(image);
    assert_eq!(table.calls.len(), 2);
    table.ask(image);
    assert_eq!(table.calls.len(), 2);
    let mut table = Table::new();
    table.inputs.insert(table.readers[0].id, None);
    table.ask(image);
    table.ask(image);
    assert_eq!(table.calls.len(), 2);
}

/// The movements that were not asked for the longest go, but never one of the call.
#[test]
fn wp1048_what_is_held_is_bounded_by_movements() {
    let asked: &[(u8, &[u32])] = &[(0, &[1])];
    let mut table = Table::new();
    for n in 0..60_u8 {
        table.ask(&[(&[n], asked)]);
    }
    assert_eq!(table.held.movements.len(), MOVEMENTS + 1);
    assert_eq!(table.held.answers.len(), MOVEMENTS + 1);
    assert_eq!(table.held.bodies.len(), MOVEMENTS + 1);
    assert_eq!(table.calls.len(), 60);
    table.ask(&[(&[59 - MOVEMENTS as u8], asked)]);
    assert_eq!(table.calls.len(), 60, "the oldest that is left");
    table.ask(&[(&[58 - MOVEMENTS as u8], asked)]);
    assert_eq!(table.calls.len(), 61, "the last that went");
    // A call with more of them than that keeps all, and the next one finds them.
    let many: Vec<[u8; 2]> = (0..40).map(|n| [n, 250]).collect();
    let images: Vec<_> = many.iter().map(|live| (&live[..], asked)).collect();
    table.ask(&images);
    table.ask(&images);
    assert_eq!(table.calls.len(), 62);
}

/// The bound in numbers: 8 more than the largest call asked for, which is one after
/// single calls.
#[test]
fn wp1048_nine_movements_are_held_after_single_calls() {
    let asked: &[(u8, &[u32])] = &[(0, &[1])];
    let mut table = Table::new();
    for n in 0..20_u8 {
        table.ask(&[(&[n], asked)]);
    }
    assert_eq!((table.held.movements.len(), table.held.answers.len()), (9, 9));
    // The ninth last is held, and the one before it is not.
    table.ask(&[(&[11], asked)]);
    assert_eq!(table.calls.len(), 20);
    table.ask(&[(&[10], asked)]);
    assert_eq!(table.calls.len(), 21);
}

/// After one call for 40 movements 48 are held, for the rest of the run.
#[test]
fn wp1048_forty_eight_movements_are_held_after_a_call_of_forty() {
    let asked: &[(u8, &[u32])] = &[(0, &[1])];
    let mut table = Table::new();
    let many: Vec<[u8; 2]> = (0..40).map(|n| [n, 250]).collect();
    let images: Vec<_> = many.iter().map(|live| (&live[..], asked)).collect();
    table.ask(&images);
    for n in 0..100_u8 {
        table.ask(&[(&[n, 251], asked)]);
    }
    assert_eq!((table.held.movements.len(), table.held.answers.len()), (48, 48));
    assert_eq!(table.calls.len(), 101);
    table.ask(&[(&[52, 251], asked)]);
    assert_eq!(table.calls.len(), 101);
    table.ask(&[(&[51, 251], asked)]);
    assert_eq!(table.calls.len(), 102);
}

/// An error of a parse is that of every image that asked, and is asked again.
#[test]
fn wp1048_an_error_is_not_held() {
    let readers = [observer(0)];
    let inputs = BTreeMap::from([(readers[0].id, Some(Digest([1; 32])))]);
    let sites = BTreeSet::from([site(1)]);
    let mut held = Held::default();
    let question = || Question {
        live: BTreeSet::new(),
        wanted: Wanted::of(vec![(&readers[0], sites.clone())]),
    };
    let mut calls = 0;
    for _ in 0..2 {
        let answered = held.ask(&readers, &inputs, &[question(), question()], |_, asked| {
            calls += 1;
            assert_eq!(asked.len(), 1);
            Ok(vec![Err("m.cpp: why".into())])
        });
        for answer in answered.ok().unwrap() {
            let Err(Failure::Input(why)) = answer.of(&readers[0], &sites) else { panic!() };
            assert_eq!(why, "m.cpp: why");
        }
    }
    assert_eq!(calls, 2);
}
