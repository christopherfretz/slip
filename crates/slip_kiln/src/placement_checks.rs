//! Cross-command keys and receipts for Kiln's opt-in placement checks.
//!
//! Two kinds of answer are closed over a whole compile database here. A fleet
//! answer (Kiln step 7) waives A5 names and A6 arms, which the database must
//! close ([`admit`]). An observed-unit answer (A8, Kiln WP-5412) promises only
//! what this command's own preprocessing shows at the cut, with Kiln's scope
//! witness; the caller closes it by the agreement rule of Kiln's design
//! (`kiln/docs/design/placement-observed-unit-scope.md` §1.3): every command
//! in which Kiln reports the position live admits it with an equal witness,
//! and an edit with several cuts is admitted only where every cut is.

use std::collections::{BTreeMap, BTreeSet};

pub use kiln_driver::WitnessOpening;
use kiln_driver::{
    A7PasteProductPolicy, AssumedExternalMacros, AssumedObservedArms, AssumedPasteProducts,
    InstanceKey, ObservedObligation, ObservedPlacement, PlacementHazard, PlacementHazardArm,
    PlacementSite,
};
use kiln_source::{FileId, Loc};
use slip_model::Digest;
use slip_model::hash::content_digest;
use slip_model::wire::Encoder;

use crate::Unit;
use crate::observed_arms::{self, Arm};

#[derive(Debug, Default)]
pub struct Check {
    pub names: BTreeSet<String>,
    pub paste_products: BTreeSet<String>,
    pub arms: BTreeSet<Arm>,
    pub incomplete: bool,
    /// A fleet answer (step 7) was given for this key; `names`, `arms` and
    /// `incomplete` describe it. `false` when only an A8 answer admitted it.
    pub fleet: bool,
    /// The direct cut this key names (keys made by [`direct`] only).
    pub cut: Option<Cut>,
    /// The scope witnesses of the A8 answers that admitted this key. More
    /// than one is a disagreement inside the command and never closes.
    pub witnesses: BTreeSet<Witness>,
}

pub type Checks = BTreeMap<Digest, Check>;
pub type Allowlist = BTreeMap<Digest, BTreeSet<Arm>>;
/// The direct keys of one edit with several cuts (a wrap: rule C5).
pub type Group = BTreeSet<Digest>;

/// What a database closed: fleet waivers by key, A8 cuts with their witness,
/// and the edits whose every cut closed together.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Closed {
    pub arms: Allowlist,
    pub observed: BTreeMap<Digest, Witness>,
    pub groups: BTreeSet<Group>,
}

impl Closed {
    pub fn is_empty(&self) -> bool {
        self.arms.is_empty() && self.observed.is_empty() && self.groups.is_empty()
    }
}

/// Discovery is provisional. Final plans use only independently closed checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy<'a> {
    Discover,
    Checked(&'a Closed),
}

/// A direct cut: an offset in the bytes one input path held.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Cut {
    pub path: Vec<u8>,
    pub content: Digest,
    pub offset: u32,
}

impl Cut {
    /// The cut of `file` at `offset`, when the unit read `file` as an input.
    pub fn of(unit: &Unit<'_>, file: FileId, offset: u32) -> Option<Cut> {
        let input = unit.input_for_file(file)?;
        Some(Cut { path: input.path.clone(), content: input.content, offset })
    }

    /// The key [`direct`] gives this cut in every command.
    pub fn key(&self) -> Digest {
        let mut encoder = Encoder::new();
        encoder.u8(0);
        encoder.bytes(&self.path);
        encoder.digest(&self.content);
        encoder.uv(u64::from(self.offset));
        content_digest(&encoder.into_bytes())
    }
}

/// Kiln's scope witness of an A8 answer (`ScopeWitness`), as compared across
/// commands: the file's content identity, the offset and the enclosing
/// openings as physical tokens with their AST names. The buffer name is left
/// out: the cut's key already binds the input path and its bytes, and two
/// commands may spell one header differently.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Witness {
    pub len: u32,
    pub hash: u64,
    pub offset: u32,
    pub openings: Vec<WitnessOpening>,
}

impl Witness {
    pub fn of(observed: &ObservedPlacement) -> Witness {
        let w = &observed.witness;
        Witness {
            len: w.content.len,
            hash: w.content.hash,
            offset: w.offset,
            openings: w.openings.clone(),
        }
    }
}

/// Kiln's liveness of a cut in one command (`position_liveness`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Liveness {
    /// The command read no file at the cut's path (Kiln's input records),
    /// and its record has no gap through which it could have.
    Unread,
    /// Kiln answered: the file's content identity and, for every entered
    /// instance of the file in translation-unit order, whether the position
    /// is live in it.
    Read { len: u32, hash: u64, live: Vec<bool> },
    /// No answer. Never "not live" (rule C2).
    Unknown(String),
}

impl Liveness {
    /// Whether the command carries an obligation for the cut, `None` without
    /// an answer.
    pub fn live(&self) -> Option<bool> {
        match self {
            Liveness::Unread => Some(false),
            Liveness::Read { live, .. } => Some(live.contains(&true)),
            Liveness::Unknown(_) => None,
        }
    }

    /// The position's liveness in each entered instance, `None` without an
    /// answer. Two positions of one file are live in the same instances of
    /// a command exactly when these are equal (rule C5).
    pub fn instances(&self) -> Option<&[bool]> {
        match self {
            Liveness::Unread => Some(&[]),
            Liveness::Read { live, .. } => Some(live),
            Liveness::Unknown(_) => None,
        }
    }
}

/// Kiln's liveness of `cut` in this command. Nothing here decides liveness:
/// the answer is Kiln's `position_liveness` for the one buffer the unit read
/// at the cut's path, or no answer.
pub fn liveness(unit: &Unit<'_>, cut: &Cut) -> Liveness {
    let unknown = |why: &str| Liveness::Unknown(why.to_owned());
    if unit.errors() != 0 {
        return unknown("errors");
    }
    let Some(pp) = unit.pp_record() else { return unknown("no_record") };
    let sm = unit.sm();
    let mut files = sm.file_ids().filter(|&file| unit.real_path(file) == Some(cut.path.as_slice()));
    let (Some(file), None) = (files.next(), files.next()) else {
        if unit.inputs().iter().any(|input| input.path == cut.path) {
            return unknown("ambiguous_buffer");
        }
        if !pp.gaps().is_empty() || !pp.images().is_empty() || pp.has_preprocessing_error() {
            return unknown("record_gap");
        }
        return Liveness::Unread;
    };
    if unit.input_for_file(file).is_none_or(|input| input.content != cut.content) {
        return unknown("content");
    }
    match kiln_driver::position_liveness(unit.ast(), sm, pp, file, cut.offset) {
        Err(reason) => Liveness::Unknown(format!("{reason:?}")),
        Ok(answer) if answer.precompiled => unknown("precompiled"),
        Ok(answer) => Liveness::Read {
            len: answer.content.len,
            hash: answer.content.hash,
            live: answer.instances.iter().map(|instance| instance.live).collect(),
        },
    }
}

/// Records an A8 answer during discovery.
pub(crate) fn record_observed(observed: &mut Checks, cut: Cut, witness: Witness) {
    let check = observed.entry(cut.key()).or_default();
    check.cut = Some(cut);
    check.witnesses.insert(witness);
}

/// Whether a checked plan admits an A8 answer at `key`: the database closed
/// the key with this witness.
pub(crate) fn admit_observed(policy: Option<&Policy<'_>>, key: &Digest, witness: &Witness) -> bool {
    match policy {
        Some(Policy::Discover) => true,
        Some(Policy::Checked(closed)) => closed.observed.get(key) == Some(witness),
        None => false,
    }
}

/// Discovery records an edit's cuts. A checked plan admits an edit that used
/// an A8 answer only when the database closed all its cuts together.
pub(crate) fn admit_group(
    policy: Option<&Policy<'_>>,
    observed: &mut Checks,
    groups: &mut BTreeSet<Group>,
    cuts: Vec<Cut>,
    used_observed: bool,
) -> bool {
    match policy {
        Some(Policy::Discover) => {
            let mut group = Group::new();
            for cut in cuts {
                let key = cut.key();
                group.insert(key);
                observed.entry(key).or_default().cut = Some(cut);
            }
            groups.insert(group);
            true
        }
        Some(Policy::Checked(closed)) => {
            !used_observed || closed.groups.contains(&cuts.iter().map(Cut::key).collect())
        }
        None => !used_observed,
    }
}

/// One step-7 finding of an admitted A8 answer, split in two so that the
/// database's records grow with its findings, not with the commands that
/// read them. `record` is the same in every command that reads the finding
/// in one configuration: the rule, the reason fleet scope gives, the
/// assumptions that waived it, the raising site, the chain opener and the
/// chain's arms, then Kiln's observed part of it (`observed={...}`: the
/// raising site's order to the cut, the obligation, and whether fleet scope
/// would refuse on it). `instance` is what names this command's entered
/// instances in it (Kiln's instance keys, whose anchored path starts in the
/// command's own files). Buffer names are replaced by input paths where the
/// unit read the buffer from exactly one. Slip derives none of it.
pub(crate) struct HazardRecord {
    pub record: String,
    pub instance: String,
}

/// One command's waived findings: record -> (the keys whose admitted A8
/// answer carries it, the command's instances in it).
pub type Hazards = BTreeMap<String, (BTreeSet<Digest>, BTreeSet<String>)>;

/// Records one waived finding of the admitted A8 answer at `key`.
pub(crate) fn record_hazard(
    hazards: &mut Hazards,
    unit: &Unit<'_>,
    hazard: &PlacementHazard,
    key: Digest,
) {
    let HazardRecord { record, instance } = hazard_record(unit, hazard);
    let entry = hazards.entry(record).or_default();
    entry.0.insert(key);
    entry.1.insert(instance);
}

pub(crate) fn hazard_record(unit: &Unit<'_>, hazard: &PlacementHazard) -> HazardRecord {
    let sm = unit.sm();
    let path = |name: &str| {
        let mut found = sm.file_ids().filter(|&f| sm.file_name(f) == name);
        match (found.next(), found.next()) {
            (Some(file), None) => unit
                .real_path(file)
                .map_or_else(|| format!("?{name}"), |p| String::from_utf8_lossy(p).into_owned()),
            _ => format!("?{name}"),
        }
    };
    let site = |site: &Option<PlacementSite>| {
        site.as_ref().map_or_else(
            || "-".to_owned(),
            |s| format!("{}:{}@{}-{}", path(&s.file), s.line, s.byte_range.0, s.byte_range.1),
        )
    };
    let arm = |a: &PlacementHazardArm| {
        format!(
            "{}#{}.{}@{}-{}:{:?}:{:?}",
            path(&a.file),
            a.chain_id,
            a.arm_index,
            a.byte_range.0,
            a.byte_range.1,
            a.liveness,
            a.condition_text
        )
    };
    let site_of = |s: &PlacementSite| site(&Some(s.clone()));
    let instance = |key: &InstanceKey| {
        let mut out = path(&key.file);
        for via in &key.path {
            out.push('<');
            out.push_str(&site_of(via));
        }
        format!("{out}#{}{}", key.anchor, if key.entered { "" } else { ":unentered" })
    };
    let arms = |arms: &[PlacementHazardArm]| arms.iter().map(arm).collect::<Vec<_>>().join(" ");
    let maybe = |key: Option<&InstanceKey>| key.map_or_else(|| "-".to_owned(), instance);
    // Kiln's A8 part of the finding (P3), as Kiln states it.
    let (observed, instances) = hazard.observed.as_ref().map_or_else(
        || ("-".to_owned(), "-".to_owned()),
        |o| {
            let (obligation, of) = match &o.obligation {
                ObservedObligation::ChainState(chain) => (
                    format!(
                        "chain_state(opener={} order={:?} arms=[{}])",
                        site_of(&chain.opener),
                        chain.order,
                        arms(&chain.arms)
                    ),
                    Some(&chain.instance),
                ),
                ObservedObligation::IncludeState { instance: at, site, entered, order } => (
                    format!(
                        "include_state(site={} entered={entered} order={order:?})",
                        site_of(site)
                    ),
                    Some(at),
                ),
                ObservedObligation::Agreement => ("agreement".to_owned(), None),
            };
            (
                format!("order={:?} obligation={obligation} demoted={}", o.order, o.demoted),
                format!("raised={} obligation={}", maybe(o.instance.as_ref()), maybe(of)),
            )
        },
    );
    HazardRecord {
        record: format!(
            "{} {:?} waived={} at={} opener={} arms=[{}] observed={{{observed}}}",
            hazard.rule,
            hazard.reason,
            hazard.waived_by.tags().join("+"),
            site(&hazard.raising_site),
            site(&hazard.chain_opener),
            arms(&hazard.arms),
        ),
        instance: instances,
    }
}

pub fn direct(unit: &Unit<'_>, file: FileId, at: u32) -> Option<Digest> {
    Cut::of(unit, file, at).map(|cut| cut.key())
}

/// Binds one query to the original bytes and the kind of edit being certified.
pub fn location(unit: &Unit<'_>, encoder: &mut Encoder, at: Loc) -> Option<()> {
    let (file, offset) = unit.sm().offset_of(at)?;
    bind_file(unit, encoder, file)?;
    encoder.uv(u64::from(offset));
    Some(())
}

fn bind_file(unit: &Unit<'_>, enc: &mut Encoder, file: FileId) -> Option<()> {
    let input = unit.input_for_file(file)?;
    enc.bytes(&input.path);
    enc.digest(&input.content);
    Some(())
}

/// Slip's A7 gate on a Kiln answer: a paste-product receipt is admitted
/// only under discovery, or when every product is on the closed allowlist.
/// An answer without plain products needs no allowlist.
pub(crate) fn paste_products_admitted(
    policy: &A7PasteProductPolicy,
    products: &AssumedPasteProducts,
) -> bool {
    products.known().is_none_or(|names| match policy {
        A7PasteProductPolicy::DiscoverAll => true,
        A7PasteProductPolicy::Allowlist(allowed) => names.is_subset(allowed),
        A7PasteProductPolicy::Off => false,
    })
}

pub(crate) fn admit(
    unit: &Unit<'_>,
    policy: Policy<'_>,
    observed: &mut Checks,
    keys: &[Digest],
    macros: &AssumedExternalMacros,
    arms: &AssumedObservedArms,
    products: &AssumedPasteProducts,
) -> bool {
    let arms = observed_arms::canonical(unit, arms);
    match policy {
        Policy::Discover => {
            for &key in keys {
                let check = observed.entry(key).or_default();
                check.fleet = true;
                match macros {
                    AssumedExternalMacros::None => {}
                    AssumedExternalMacros::Known(names) => {
                        check.names.extend(names.iter().cloned());
                    }
                    AssumedExternalMacros::Unknown => check.incomplete = true,
                }
                if let Some(products) = products.known() {
                    check.paste_products.extend(products.iter().cloned());
                }
                if let Some(arms) = &arms {
                    check.arms.extend(arms.iter().cloned());
                } else {
                    check.incomplete = true;
                }
            }
            arms.is_some_and(|arms| arms.is_empty() || !keys.is_empty())
        }
        Policy::Checked(closed) => arms.is_some_and(|arms| {
            arms.is_empty()
                || (!keys.is_empty()
                    && keys
                        .iter()
                        .all(|key| closed.arms.get(key).is_some_and(|known| arms.is_subset(known))))
        }),
    }
}

#[cfg(test)]
mod tests {
    /// WP-224: Slip admits an A7 receipt only inside the closed allowlist
    /// (or while discovering), never with A7 off.
    #[test]
    fn a7_receipt_gate_admits_only_allowlisted_products() {
        let receipt = |names: &[&str]| {
            AssumedPasteProducts::Known(names.iter().map(|&n| n.to_owned()).collect())
        };
        let allow = |names: &[&str]| {
            A7PasteProductPolicy::Allowlist(names.iter().map(|&n| n.to_owned()).collect())
        };
        let none = AssumedPasteProducts::None;
        assert!(paste_products_admitted(&A7PasteProductPolicy::Off, &none));
        assert!(paste_products_admitted(&allow(&[]), &none));
        assert!(!paste_products_admitted(&A7PasteProductPolicy::Off, &receipt(&["P"])));
        assert!(paste_products_admitted(&A7PasteProductPolicy::DiscoverAll, &receipt(&["P"])));
        assert!(paste_products_admitted(&allow(&["P", "Q"]), &receipt(&["P"])));
        assert!(!paste_products_admitted(&allow(&["P"]), &receipt(&["P", "Q"])));
        assert!(!paste_products_admitted(&allow(&[]), &receipt(&["P"])));
    }

    use kiln_driver::WaivedArmTarget;
    use slip_model::Phase;

    use super::*;
    use crate::tree::Tree;
    use crate::{ParseOptions, parse_observer_with};

    /// F2 (ii): `admit` under `Policy::Checked` rejects any waived arm outside
    /// `allowed[key]` (or for a missing key / empty key slice) and admits only
    /// when every key's allowlist covers the waived arm set.
    #[test]
    fn admit_checked_rejects_arm_outside_key_allowlist() {
        let header = "#if MODE\nint dead;\n#endif\nint ok = 1;\n";
        let parent =
            crate::case_scratch::Scratch::in_test_root_or_temp("slip-kiln-admit-checked").unwrap();
        let tree = Tree::new(
            &parent,
            "admit-checked",
            &[("h.h", header.as_bytes()), ("m.cpp", b"#define MODE 0\n#include \"h.h\"\n")],
        )
        .unwrap();
        let observer = tree.observer("m.cpp", "c++17", &[]);
        let options = ParseOptions { pp_record: true, ..Default::default() };
        let (shard, ran) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
            let sm = unit.sm();
            let h_path = tree.root().join("h.h");
            let file = sm
                .file_ids()
                .find(|&f| unit.real_path(f) == Some(h_path.as_os_str().as_encoded_bytes()))
                .expect("h.h file id");
            let target = WaivedArmTarget::ConditionalArm {
                file: sm.file_name(file).to_owned(),
                chain_id: 0,
                arm_index: 0,
                byte_range: (0, 8),
                condition_text: "#if MODE".to_owned(),
            };
            let waived = AssumedObservedArms::Known(BTreeSet::from([target]));
            let canonical_arms = observed_arms::canonical(unit, &waived).expect("canonical arms");
            let key = direct(unit, file, 0).expect("cut key");
            let other_key = Digest([0xAB; 32]);
            let mut checks = Checks::new();

            // Key missing from allowlist -> refused.
            let empty_allowlist = Allowlist::new();
            assert!(!admit(
                unit,
                Policy::Checked(&Closed { arms: empty_allowlist.clone(), ..Closed::default() }),
                &mut checks,
                &[key],
                &AssumedExternalMacros::None,
                &waived,
                &AssumedPasteProducts::None,
            ));

            // Allowlist has the arm under a different key only -> refused.
            let wrong_key = Allowlist::from([(other_key, canonical_arms.clone())]);
            assert!(!admit(
                unit,
                Policy::Checked(&Closed { arms: wrong_key.clone(), ..Closed::default() }),
                &mut checks,
                &[key],
                &AssumedExternalMacros::None,
                &waived,
                &AssumedPasteProducts::None,
            ));

            // Allowlist has the key with an empty arm set -> refused.
            let missing_arm = Allowlist::from([(key, BTreeSet::new())]);
            assert!(!admit(
                unit,
                Policy::Checked(&Closed { arms: missing_arm.clone(), ..Closed::default() }),
                &mut checks,
                &[key],
                &AssumedExternalMacros::None,
                &waived,
                &AssumedPasteProducts::None,
            ));

            // Allowlist covers the arm for `key` -> admitted.
            let matching = Allowlist::from([(key, canonical_arms)]);
            assert!(admit(
                unit,
                Policy::Checked(&Closed { arms: matching.clone(), ..Closed::default() }),
                &mut checks,
                &[key],
                &AssumedExternalMacros::None,
                &waived,
                &AssumedPasteProducts::None,
            ));
        })
        .unwrap();
        assert_eq!(shard.outcome.errors, 0, "{}", shard.outcome.message);
        ran.unwrap();
    }

    /// A position Kiln admits on A6 observed arms that the checked plan has not
    /// closed is Slip's refusal (`ArmsUnclosed`), never Kiln's `UnknownText`;
    /// with the arms closed for its key it is admitted.
    #[test]
    fn unclosed_arms_are_slips_refusal_not_kilns() {
        use crate::openings::{PlacementAssumptions, PlacementOptions, PlacementRefusal};
        let header = "#ifdef A6_SCOPE\n#define WRAP namespace hidden {\nWRAP\n#undef WRAP\n\
                      #define WRAP }\nWRAP\n#undef WRAP\n#endif\n\
                      namespace legacy {\nint a;\nint b;\n}\n";
        let at = u32::try_from(header.find("int b;").unwrap()).unwrap();
        let parent =
            crate::case_scratch::Scratch::in_test_root_or_temp("slip-kiln-arms-unclosed").unwrap();
        let tree = Tree::new(
            &parent,
            "arms-unclosed",
            &[("h.h", header.as_bytes()), ("m.cpp", b"#include \"h.h\"\n")],
        )
        .unwrap();
        let observer = tree.observer("m.cpp", "c++17", &[]);
        let a6 = PlacementOptions::with_a5_discover_all().with_a6_observed_configurations(true);
        let header_of = |unit: &Unit<'_>| {
            let h_path = tree.root().join("h.h");
            unit.sm()
                .file_ids()
                .find(|&f| unit.real_path(f) == Some(h_path.as_os_str().as_encoded_bytes()))
                .expect("h.h file id")
        };
        // Kiln admits the position on A6, waiving the arm this command skips.
        let options = ParseOptions {
            pp_record: true,
            written: true,
            placement: Some(&a6),
            ..Default::default()
        };
        let (_, arms) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
            let file = header_of(unit);
            let answer = kiln_driver::placement_admissible_with_options(
                unit.ast(),
                unit.sm(),
                unit.pp_record().unwrap(),
                file,
                at,
                &a6,
            )
            .expect("Kiln admits on A6");
            assert!(answer.assumptions.contains(PlacementAssumptions::A6_OBSERVED_CONFIGURATIONS));
            (
                direct(unit, file, at).unwrap(),
                observed_arms::canonical(unit, &answer.assumed_observed_arms).unwrap(),
            )
        })
        .unwrap();
        let (key, arms) = arms.unwrap();
        assert!(!arms.is_empty());
        let query = |closed: &Closed| {
            let policy = Policy::Checked(closed);
            let options = ParseOptions {
                pp_record: true,
                written: true,
                placement: Some(&a6),
                placement_checks: Some(&policy),
                ..Default::default()
            };
            let (_, answer) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
                unit.placement_admissible(header_of(unit), at).map(drop)
            })
            .unwrap();
            answer.unwrap()
        };
        assert_eq!(query(&Closed::default()), Err(PlacementRefusal::ArmsUnclosed));
        let closed = Closed { arms: Allowlist::from([(key, arms)]), ..Closed::default() };
        assert_eq!(query(&closed), Ok(()));
    }

    /// C2: a command that does not read the cut's file, but whose record has
    /// a gap (here a named module imported from its image), may have read the
    /// file through that gap: it gives no liveness (`record_gap`), never
    /// `Unread`. A command with a complete record that does not read the
    /// file gives `Unread`.
    #[test]
    fn a_record_gap_gives_no_liveness() {
        let parent =
            crate::case_scratch::Scratch::in_test_root_or_temp("slip-kiln-liveness-gap").unwrap();
        let tree = Tree::new(
            &parent,
            "liveness-gap",
            &[
                ("m.cppm", b"export module m;\nexport int v = 42;\n"),
                ("main.cpp", b"import m;\nint f() { return v; }\n"),
                ("plain.cpp", b"int g() { return 0; }\n"),
                ("h.h", b"namespace legacy {\nint a;\n}\n"),
            ],
        )
        .unwrap();
        let root = tree.root().to_string_lossy().into_owned();
        let (module, image) = (format!("{root}/m.cppm"), format!("{root}/m.pcm"));
        crate::tree::run_kiln(&[
            "-std=c++20",
            "-fkiln-bmi-image",
            "-fkiln-reproducible-time",
            "--precompile",
            &module,
            "-o",
            &image,
        ])
        .expect("module image");
        let cut =
            Cut { path: format!("{root}/h.h").into_bytes(), content: Digest([0; 32]), offset: 19 };
        let options = ParseOptions { pp_record: true, written: true, ..Default::default() };
        let liveness_in = |main: &str, args: &[&str]| {
            let observer = tree.observer(main, "c++20", args);
            let (_, answer) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
                assert_eq!(unit.errors(), 0);
                liveness(unit, &cut)
            })
            .unwrap();
            answer.unwrap()
        };
        let mapping = format!("-fmodule-file=m={image}");
        assert_eq!(
            liveness_in("main.cpp", &["-fkiln-bmi-image", &mapping]),
            Liveness::Unknown("record_gap".to_owned())
        );
        assert_eq!(liveness_in("plain.cpp", &[]), Liveness::Unread);
    }

    /// C5 for sessions: a checked plan admits an A8 requalification session
    /// only with its group closed, even when the database closed every
    /// observed position with the session's witness.
    #[test]
    fn an_observed_session_needs_its_closed_group() {
        use crate::kiln::ast::{NsCounterfactual, NsRef};
        let source = "namespace origin { int one(); }\nnamespace dest {\nint x;\n}\n";
        let at = u32::try_from(source.find("int x;").unwrap()).unwrap();
        let parent =
            crate::case_scratch::Scratch::in_test_root_or_temp("slip-kiln-session-group").unwrap();
        let tree = Tree::new(&parent, "session-group", &[("m.cpp", source.as_bytes())]).unwrap();
        let observer = tree.observer("m.cpp", "c++17", &[]);
        // Certifies the session that moves `one` to `x` under `policy`: the
        // verdict, the session's observations and the groups discovery kept.
        let certify = |policy: &Policy<'_>| {
            let options = ParseOptions {
                pp_record: true,
                written: true,
                placement_checks: Some(policy),
                ..Default::default()
            };
            let (_, answer) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
                let (ast, sm) = (unit.ast(), unit.sm());
                let file = unit.main_file().unwrap();
                let mut openings = ast.namespace_defs();
                let (from, to) = (openings.next().unwrap().decl, openings.next().unwrap().decl);
                let one = ast.decls.members(from).next().unwrap();
                let add = [(NsRef::Real(to), one)];
                let remove = [(NsRef::Real(from), one)];
                let cf = NsCounterfactual { add: &add, remove: &remove, ..NsCounterfactual::NONE };
                let placements = [(one, sm.loc(file, at))];
                let (options, _) = unit.observed_session_options().expect("an A8 policy");
                let session = kiln_driver::RequalSession::with_placements_options(
                    ast,
                    sm,
                    unit.pp_record().unwrap(),
                    &cf,
                    &placements,
                    &options,
                )
                .expect("an A8 session");
                let witnesses: BTreeMap<Digest, Witness> = session
                    .observed_placements()
                    .iter()
                    .map(|p| (Cut::of(unit, file, p.witness.offset).unwrap().key(), Witness::of(p)))
                    .collect();
                let certified = unit.certify_observed_session(&session);
                (certified, witnesses, unit.take_placement_discovery().groups)
            })
            .unwrap();
            answer.unwrap()
        };
        let (discovered, witnesses, groups) = certify(&Policy::Discover);
        assert!(discovered);
        assert_eq!(witnesses.len(), 1);
        assert_eq!(groups.len(), 1);
        let positions = Closed { observed: witnesses, ..Closed::default() };
        assert!(!certify(&Policy::Checked(&positions)).0, "no closed group");
        let whole = Closed { groups, ..positions.clone() };
        assert!(certify(&Policy::Checked(&whole)).0, "the closed group");
    }

    fn observed_witness(name: &str) -> Witness {
        Witness {
            len: 10,
            hash: 1,
            offset: 4,
            openings: vec![WitnessOpening {
                head: 0,
                brace: 2,
                name: Some(name.to_owned()),
                inline: false,
            }],
        }
    }

    fn observed_cut(offset: u32) -> Cut {
        Cut { path: b"/src/h.h".to_vec(), content: Digest([1; 32]), offset }
    }

    /// A checked plan admits an A8 answer only with the witness the database
    /// closed for that cut (rule C4); without a policy, never.
    #[test]
    fn admit_observed_requires_the_closed_witness() {
        let key = observed_cut(4).key();
        let closed = Closed {
            observed: BTreeMap::from([(key, observed_witness("legacy"))]),
            ..Closed::default()
        };
        let checked = Policy::Checked(&closed);
        assert!(admit_observed(Some(&checked), &key, &observed_witness("legacy")));
        assert!(!admit_observed(Some(&checked), &key, &observed_witness("other")));
        assert!(!admit_observed(
            Some(&checked),
            &observed_cut(5).key(),
            &observed_witness("legacy")
        ));
        assert!(!admit_observed(None, &key, &observed_witness("legacy")));
        assert!(admit_observed(Some(&Policy::Discover), &key, &observed_witness("other")));
    }

    /// A checked plan admits an edit that used an A8 answer only when the
    /// database closed exactly its cuts as one group (rule C5).
    #[test]
    fn admit_group_requires_the_closed_group_for_an_observed_edit() {
        let (lo, hi) = (observed_cut(4), observed_cut(9));
        let mut checks = Checks::new();
        let mut groups = BTreeSet::new();
        assert!(admit_group(
            Some(&Policy::Discover),
            &mut checks,
            &mut groups,
            vec![lo.clone(), hi.clone()],
            true
        ));
        let group = Group::from([lo.key(), hi.key()]);
        assert_eq!(groups, BTreeSet::from([group.clone()]));
        assert_eq!(checks.get(&hi.key()).and_then(|check| check.cut.as_ref()), Some(&hi));

        let closed = Closed { groups: BTreeSet::from([group]), ..Closed::default() };
        let checked = Policy::Checked(&closed);
        let mut groups = BTreeSet::new();
        let both = vec![lo.clone(), hi.clone()];
        assert!(admit_group(Some(&checked), &mut checks, &mut groups, both, true));
        let one = vec![lo.clone()];
        assert!(!admit_group(Some(&checked), &mut checks, &mut groups, one.clone(), true));
        assert!(admit_group(Some(&checked), &mut checks, &mut groups, one.clone(), false));
        assert!(!admit_group(None, &mut checks, &mut groups, one, true));
    }
}
