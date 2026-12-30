//! WP-1014. The search keeps every judgment, and an image that comes back gets the kept
//! one (`spec/landed/migrate/WP-583.md` §2). Its frame has to give back all that it was
//! taken of, though it holds only what differs from the others.
use super::super::tests::{at, write};
use super::*;
use protocol::{ImageId, Judgment, Outcome, Reader, Readers, Retry, Stop};
use slip_reduce::ladder::Proposal;
use slip_refactor::relocate::requalify::ContestTally;

/// Every map over three keys with two values.
fn maps() -> Vec<BTreeMap<u8, u8>> {
    let entry = |n: u32, key: u32| {
        let value = (n / 3_u32.pow(key) % 3) as u8;
        (value > 0).then_some((key as u8, value))
    };
    (0..27).map(|n| (0..3).filter_map(|key| entry(n, key)).collect()).collect()
}

#[test]
fn wp1014_a_shared_map_reads_and_restores_as_the_one_it_was_taken_of() {
    let maps = maps();
    for first in &maps {
        for now in &maps {
            let whole = Since::whole(first);
            let since = Since::like(now, &whole);
            let differ = (0..3).filter(|key| first.get(key) != now.get(key)).count();
            if differ > now.len() / 2 {
                assert!(since.changed.is_empty() && *since.first == *now);
            } else {
                assert!(Rc::ptr_eq(&since.first, &whole.first), "{first:?} {now:?}");
                assert_eq!(since.changed.len(), differ);
            }
            assert!((0..3).all(|key| since.get(&key) == now.get(&key)));
            assert_eq!(since.iter().count(), now.len());
            assert_eq!(since.iter().map(|(k, v)| (*k, *v)).collect::<BTreeMap<_, _>>(), *now);
            // Whether or not it is most of the map, what is held as a change is read so.
            let changed = differences(first, now).into_iter().map(|(k, v)| (*k, v.copied()));
            let since = Since { first: Rc::new(first.clone()), changed: changed.collect() };
            for other in &maps {
                let mut map = other.clone();
                since.restore(&mut map);
                assert_eq!(map, *now, "{first:?} {other:?}");
            }
        }
    }
}

const SITES: u64 = 20;

fn place(n: u64) -> Site {
    at(n * 10)
}

/// Each site has two spellings beside its own one.
fn projection() -> Projection {
    let mut pass = Sweep::default();
    for n in 0..SITES {
        pass.proposals.add(Proposal {
            site: place(n),
            rungs: vec![(0, write(b"acme")), (1, write(b"::acme"))],
            subjects: vec![Digest([1; 32])],
            unit: vec![],
        });
    }
    pass.finish(&Offers::default(), &ContestTally::default())
}

type State = (Ladders, BTreeMap<Site, SiteAnswer>, BTreeMap<Site, BTreeSet<Digest>>);

fn state(p: &Projection) -> State {
    (p.ladders.clone(), p.checked_slots.clone(), p.base_readers.clone())
}

fn digest(n: u8) -> protocol::Digest {
    [n; 32]
}

fn id(overlay: u8, declared: u8) -> ImageId {
    ImageId { plan: digest(0), overlay: digest(overlay), declared: digest(declared) }
}

/// The next image: its identity, the site that it goes on at, the declaration that its
/// judgment ends with, and what its one reader says.
#[derive(Clone, Copy)]
struct Shot {
    id: ImageId,
    step: u64,
    judged: protocol::Digest,
    accepted: bool,
    gate: bool,
}

fn shot(n: u8, accepted: bool) -> Shot {
    Shot { id: id(n, 0), step: n.into(), judged: digest(0), accepted, gate: true }
}

struct Kept {
    frame: Frame,
    judged: protocol::Digest,
    gate: bool,
}

type Image = (Shot, protocol::Files, Frame);

struct Frames {
    p: Projection,
    shots: std::vec::IntoIter<Shot>,
    /// A copy of all that the frame of each judgment was taken of.
    taken: BTreeMap<ImageId, State>,
    /// For each judgment the map that its sites share, and how many it has of its own.
    held: Vec<(*const BTreeMap<Site, Ladder>, usize)>,
    /// The controls that something was projected from.
    from: Vec<ImageId>,
}

impl Frames {
    /// The comparison writes an answer for every site, and refutes one.
    fn compare(&mut self, (shot, _, frame): &Image) -> Kept {
        frame.restore(&mut self.p);
        self.p.checked_slots.clear();
        self.p.base_readers.clear();
        for n in 0..SITES {
            let refuted = n == shot.step;
            let answer = if refuted { SiteAnswer::Refuted } else { SiteAnswer::Confirmed };
            self.p.checked_slots.insert(place(n), answer);
            self.p.base_readers.insert(place(n), BTreeSet::from([Digest([n as u8; 32])]));
        }
        let frame = Frame::like(&self.p, frame);
        Kept { frame, judged: shot.judged, gate: shot.gate }
    }

    fn reader(accepted: bool) -> Reader {
        let inputs = Rc::new(BTreeSet::from([b"unchanged".to_vec()]));
        Reader { accepted, inputs, ..Reader::default() }
    }
}

impl protocol::Driver for Frames {
    type Image = Image;
    type Evidence = Kept;
    type Error = std::convert::Infallible;

    fn identity(&self, image: &Image) -> ImageId {
        image.0.id
    }

    fn files<'a>(&self, image: &'a Image) -> &'a protocol::Files {
        &image.1
    }

    fn judge(&mut self, image: &Image) -> std::result::Result<Judgment<Kept>, Self::Error> {
        let kept = self.compare(image);
        let judged = ImageId { declared: image.0.judged, ..image.0.id };
        self.taken.entry(judged).or_insert_with(|| state(&self.p));
        self.held.push((Rc::as_ptr(&kept.frame.sites.first), kept.frame.sites.changed.len()));
        let readers = BTreeMap::from([(digest(1), Self::reader(image.0.accepted))]);
        Ok(Judgment { evidence: kept, readers })
    }

    fn judged_id(&self, original: ImageId, answer: &Judgment<Kept>) -> ImageId {
        ImageId { declared: answer.evidence.judged, ..original }
    }

    fn gate(&self, answer: &Judgment<Kept>) -> bool {
        answer.evidence.gate
    }

    /// The check of the reader accepts it.
    fn retry(
        &mut self,
        image: &Image,
        reader: protocol::Digest,
        _: &Judgment<Kept>,
    ) -> std::result::Result<Retry<Kept>, Self::Error> {
        let evidence = self.compare(image);
        assert_eq!(reader, digest(1));
        Ok(Retry::Reconciled { reader: Self::reader(true), evidence })
    }

    fn propose(
        &mut self,
        _: &protocol::Control<Image, Kept>,
        _: &protocol::Ledger,
    ) -> std::result::Result<Vec<Unit>, Self::Error> {
        let left = self.shots.len() as u8;
        let unit = Delta::Insert { kind: "import", anchor: digest(left), text: digest(0) };
        Ok(if left == 0 { vec![] } else { vec![Unit::one(unit)] })
    }

    fn project(
        &mut self,
        c: &protocol::Control<Image, Kept>,
        _: &[Unit],
    ) -> std::result::Result<Option<Image>, Self::Error> {
        c.judgment.evidence.frame.restore(&mut self.p);
        assert_eq!(state(&self.p), self.taken[&c.id], "after {:?}", self.from);
        self.from.push(c.id);
        let shot = self.shots.next().expect("one image for each unit");
        assert!(self.p.ladders.advance(&place(shot.step)));
        let files = BTreeMap::from([(b"a".to_vec(), shot.id.overlay)]);
        Ok(Some((shot, files, Frame::like(&self.p, &c.judgment.evidence.frame))))
    }
}

fn play(shots: Vec<Shot>) -> (Outcome<Image, Kept>, Frames) {
    let p = projection();
    let first = (shot(0, true), protocol::Files::new(), Frame::capture(&p));
    let mut frames =
        Frames { p, shots: shots.into_iter(), taken: BTreeMap::new(), held: vec![], from: vec![] };
    let out = protocol::run(&mut frames, first, Readers::from([digest(1)]), 40).unwrap();
    (out, frames)
}

/// The control's judgment gives back what it was taken of.
fn assert_control(out: &Outcome<Image, Kept>, frames: &mut Frames, id: ImageId) {
    let control = out.control.as_ref().unwrap();
    assert_eq!(control.id, id);
    control.judgment.evidence.frame.restore(&mut frames.p);
    assert_eq!(state(&frames.p), frames.taken[&id]);
}

/// Image 1 comes back when image 2 is the control, and image 3 is made from it.
#[test]
fn wp1014_a_judgment_from_the_cache_is_the_first_one() {
    let shots = [1, 2, 1, 3].map(|n| shot(n, true));
    let (out, mut frames) = play(shots.to_vec());
    assert_eq!((out.judgments, out.reuses, out.stop), (4, 1, Stop::Published));
    assert_eq!(frames.from, [0, 1, 2, 1].map(|n| id(n, 0)));
    assert_control(&out, &mut frames, id(3, 0));
    // Image 3 went on from image 1: image 2 left nothing.
    let chosen = |n| frames.p.ladders.sites[&place(n)].number();
    assert_eq!([1, 2, 3].map(chosen), [2, 1, 2]);
}

/// However many images were judged before, a judgment holds the sites that its image has
/// otherwise than the first one.
#[test]
fn wp1014_a_judgment_holds_only_what_its_trials_changed() {
    let (out, frames) = play((1..=8).map(|n| shot(n, true)).collect());
    assert_eq!(out.judgments, 9);
    let first = frames.held[0].0;
    assert_eq!(frames.held, (0..=8).map(|changed| (first, changed)).collect::<Vec<_>>());
}

/// The check of its reader puts image 1 right. When it comes back it is accepted without
/// another check, and it still gives back its choices.
#[test]
fn wp1014_a_corrected_judgment_is_the_one_that_comes_back() {
    let (out, mut frames) = play(vec![shot(1, false), shot(2, true), shot(1, false)]);
    assert_eq!((out.judgments, out.reuses, out.reader_retries), (3, 1, 1));
    assert!(out.generations[2].trials[0].regressed.is_empty());
    assert_control(&out, &mut frames, id(1, 0));
    assert!(out.control.unwrap().judgment.readers[&digest(1)].accepted);
}

/// An image under another name turns out to be image 1. Its judgment differs from the
/// kept one in what the reader says or in the gate alone, or in nothing.
#[test]
fn wp1014_a_kept_judgment_is_still_contradicted() {
    for (accepted, gate, stop) in [
        (true, true, Stop::Published),
        (false, true, Stop::Rejected),
        (true, false, Stop::GateRejected),
    ] {
        let again = Shot { id: id(1, 7), accepted, gate, ..shot(1, true) };
        let (out, _) = play(vec![shot(1, true), shot(2, true), again]);
        assert_eq!((out.judgments, out.stop), (4, stop));
        assert_eq!(out.forward_stop == "judgments_disagreed", stop != Stop::Published);
    }
}
