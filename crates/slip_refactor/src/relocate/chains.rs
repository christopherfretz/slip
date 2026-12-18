//! The refusal-chain census (`spec/harness.md` §6.6, `requal-chains.<round>`).
//!
//! The requalification steps stop at the first refusal of a site. In census mode
//! (`SLIP_REQUAL_CENSUS=1`, the driver's `--migrate-census` worker flag) a refused
//! site keeps evaluating each later step as if the earlier refusal had admitted,
//! and the ordered chain of outcomes is recorded here. The census only observes:
//! it never adds a claim, a pin, a note or a counter, and a step that needs the
//! earlier step's output records [`Outcome::BlockedBy`] instead of an answer.

use std::fmt::Write as _;

/// One requalification step a chain records, in the order the planner takes
/// them at a site of its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Step {
    /// A root opening's block-level refusal from the basis (W1, the fold's
    /// `BlockRefusalKind`) or an opening's inline mismatch.
    Block,
    /// A root opening's wrap plan (rule H-F: `stay_not_honoured`, or
    /// `macro_body` for a macro-opened root).
    Wrap,
    /// The retained split proof of a wrapped root's first cut.
    RootCut,
    /// Where a name's bytes are (`Sites`): a root opening's name token or a
    /// class X written name that is not plain file text.
    Located,
    /// A tier-1 or tier-2 landing's own chain (`crossing`, `macro_body`).
    Landing,
    /// P0's proposal for a written name (`spec/migrate.md` §11.3).
    P0,
    /// The concrete split session a spelling asks for (Kiln's
    /// `SplitSegmentRefusal`).
    SplitSession,
    /// The spelling ladder (§11.5).
    Spell,
    /// A function or variable declarator's exact-site placement proof.
    Declarator,
    /// A using-declarator's or macro-split reference's placement certificate.
    Certificate,
    /// The S2 linkage-identity guard of a staying declared-only entity.
    Linkage,
    /// A using-directive's U1 visibility rules.
    Dvu,
}

impl Step {
    /// Every step, in declaration order.
    pub const ALL: [Step; 12] = [
        Step::Block,
        Step::Wrap,
        Step::RootCut,
        Step::Located,
        Step::Landing,
        Step::P0,
        Step::SplitSession,
        Step::Spell,
        Step::Declarator,
        Step::Certificate,
        Step::Linkage,
        Step::Dvu,
    ];

    /// The step's name in `requal-chains.<round>`.
    pub fn name(self) -> &'static str {
        match self {
            Step::Block => "block",
            Step::Wrap => "wrap",
            Step::RootCut => "root_cut",
            Step::Located => "located",
            Step::Landing => "landing",
            Step::P0 => "p0",
            Step::SplitSession => "split_session",
            Step::Spell => "spell",
            Step::Declarator => "declarator",
            Step::Certificate => "certificate",
            Step::Linkage => "linkage",
            Step::Dvu => "dvu",
        }
    }

    /// The Kiln record (or basis record) the step reads.
    pub fn record(self) -> &'static str {
        match self {
            Step::Block | Step::Dvu => "basis.decisions",
            Step::Wrap => "kiln.openings",
            Step::RootCut | Step::SplitSession => "kiln.requal.split",
            Step::Located => "kiln.sites",
            Step::Landing => "kiln.written_refs.chain",
            Step::P0 => "kiln.written_refs.routes",
            Step::Spell => "kiln.requal.respell",
            Step::Declarator => "kiln.requal.declarator",
            Step::Certificate => "kiln.requal.certificate",
            Step::Linkage => "kiln.identity_move",
        }
    }

    /// The step named `name`.
    pub fn parse(name: &str) -> Option<Step> {
        Step::ALL.into_iter().find(|s| s.name() == name)
    }
}

/// What one step answered at a site.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Outcome {
    Admitted,
    /// The step refused, with its reason (a claim reason's name, with a cause or
    /// code after `:` where the planner has one).
    Refused(String),
    /// The step needs the output of this earlier step, which refused: it was not
    /// run, and no answer is made up for it.
    BlockedBy(Step),
}

impl Outcome {
    fn text(&self) -> String {
        match self {
            Outcome::Admitted => "admitted".to_owned(),
            Outcome::Refused(reason) => format!("refused:{reason}"),
            Outcome::BlockedBy(step) => format!("blocked_by:{}", step.name()),
        }
    }

    fn parse(text: &str) -> Option<Outcome> {
        if text == "admitted" {
            return Some(Outcome::Admitted);
        }
        if let Some(reason) = text.strip_prefix("refused:") {
            return Some(Outcome::Refused(reason.to_owned()));
        }
        text.strip_prefix("blocked_by:").and_then(Step::parse).map(Outcome::BlockedBy)
    }
}

/// One step's outcome at a site, with the subject it was asked about.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Link {
    pub step: Step,
    pub outcome: Outcome,
    /// The display name of what the step was asked about (empty when it is the
    /// chain's own name).
    pub subject: String,
}

impl Link {
    /// A link whose subject is the chain's own name.
    pub fn new(step: Step, outcome: Outcome) -> Link {
        Link { step, outcome, subject: String::new() }
    }

    /// A refusal for `reason`.
    pub fn refused(step: Step, reason: impl Into<String>) -> Link {
        Link::new(step, Outcome::Refused(reason.into()))
    }
}

/// The ordered outcomes of one refused site in one observer.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Chain {
    /// The site's file (`FileRef::path`, as the edit set names it).
    pub path: Vec<u8>,
    pub lo: u64,
    pub hi: u64,
    /// The site's written name or opening name.
    pub name: String,
    pub links: Vec<Link>,
}

impl Chain {
    /// The chain's signature: its links that did not admit, in order,
    /// `step=outcome` joined by ` > `.
    pub fn signature(&self) -> String {
        let mut out = String::new();
        for link in self.links.iter().filter(|l| l.outcome != Outcome::Admitted) {
            if !out.is_empty() {
                out.push_str(" > ");
            }
            let _ = write!(out, "{}={}", link.step.name(), link.outcome.text());
        }
        out
    }

    /// Whether some link refused.
    pub fn refused(&self) -> bool {
        self.links.iter().any(|l| matches!(l.outcome, Outcome::Refused(_)))
    }
}

/// `text` with no tab, newline or `;` (the separators of the format).
fn clean(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\t' | '\n' | '\r' => ' ',
            ';' => ',',
            c => c,
        })
        .collect()
}

/// One link's column: `step=<step>;outcome=<outcome>;record=<record>;subject=<name>`.
pub fn link_column(link: &Link) -> String {
    format!(
        "step={};outcome={};record={};subject={}",
        link.step.name(),
        clean(&link.outcome.text()),
        link.step.record(),
        clean(&link.subject)
    )
}

/// The columns of one chain after its site: `<path> TAB <lo> TAB <hi> TAB <name>`
/// then a column per link.
fn chain_columns(chain: &Chain, out: &mut Vec<u8>) {
    out.extend_from_slice(&chain.path);
    let _ = write!(Sink(out), "\t{}\t{}\t{}", chain.lo, chain.hi, clean(&chain.name));
    for link in &chain.links {
        out.push(b'\t');
        out.extend_from_slice(link_column(link).as_bytes());
    }
}

struct Sink<'a>(&'a mut Vec<u8>);

impl std::fmt::Write for Sink<'_> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.extend_from_slice(s.as_bytes());
        Ok(())
    }
}

/// One observer's chains as the worker hands them to the driver: a line per
/// chain, `<path> TAB <lo> TAB <hi> TAB <name>` then a column per link.
pub fn encode(chains: &[Chain]) -> Vec<u8> {
    let mut out = Vec::new();
    for chain in chains {
        chain_columns(chain, &mut out);
        out.push(b'\n');
    }
    out
}

/// One chain's line of `requal-chains.<round>` (`spec/harness.md` §6.6):
/// `chain TAB <path> TAB <lo> TAB <hi> TAB <name> TAB obs=<n> TAB pins=<keys>
/// TAB blocking=<bool> TAB signature=<signature>` then a column per link.
pub fn write_line(
    chain: &Chain,
    observers: u64,
    pins: &[String],
    blocking: bool,
    out: &mut Vec<u8>,
) {
    out.extend_from_slice(b"chain\t");
    out.extend_from_slice(&chain.path);
    let _ = write!(
        Sink(out),
        "\t{}\t{}\t{}\tobs={observers}\tpins={}\tblocking={blocking}\tsignature={}",
        chain.lo,
        chain.hi,
        clean(&chain.name),
        pins.join(","),
        clean(&chain.signature()),
    );
    for link in &chain.links {
        out.push(b'\t');
        out.extend_from_slice(link_column(link).as_bytes());
    }
    out.push(b'\n');
}

/// The chains [`encode`] wrote.
///
/// # Errors
///
/// A line without its four site columns, an offset that is not a number, or a
/// link column that does not parse.
pub fn decode(bytes: &[u8]) -> Result<Vec<Chain>, String> {
    let mut out = Vec::new();
    for line in bytes.split(|&b| b == b'\n').filter(|l| !l.is_empty()) {
        let mut cols = line.split(|&b| b == b'\t');
        let bad = || format!("requal chain line `{}`", String::from_utf8_lossy(line));
        let path = cols.next().ok_or_else(bad)?.to_vec();
        let text = |cols: &mut dyn Iterator<Item = &[u8]>| {
            cols.next().and_then(|c| std::str::from_utf8(c).ok()).map(str::to_owned)
        };
        let lo = text(&mut cols).and_then(|t| t.parse().ok()).ok_or_else(bad)?;
        let hi = text(&mut cols).and_then(|t| t.parse().ok()).ok_or_else(bad)?;
        let name = text(&mut cols).ok_or_else(bad)?;
        let mut links = Vec::new();
        for col in cols {
            let col = std::str::from_utf8(col).map_err(|_| bad())?;
            links.push(parse_link(col).ok_or_else(bad)?);
        }
        out.push(Chain { path, lo, hi, name, links });
    }
    Ok(out)
}

fn parse_link(col: &str) -> Option<Link> {
    let mut step = None;
    let mut outcome = None;
    let mut subject = String::new();
    for field in col.split(';') {
        let (k, v) = field.split_once('=')?;
        match k {
            "step" => step = Step::parse(v),
            "outcome" => outcome = Outcome::parse(v),
            "subject" => v.clone_into(&mut subject),
            "record" => {}
            _ => return None,
        }
    }
    Some(Link { step: step?, outcome: outcome?, subject })
}

/// A Kiln refusal reason as a chain reason: its `Debug` form with the payload
/// that names a unit's own ids (`DeclId(3)`, `Symbol(7)`) left out, so that
/// one refusal reads the same in every observer.
pub fn kiln_reason(debug: &str) -> String {
    let mut out = String::new();
    for part in debug.split(['(', ')', ',', ' ']).filter(|p| !p.is_empty()) {
        if !part.starts_with(|c: char| c.is_ascii_uppercase())
            || matches!(part, "DeclId" | "Symbol" | "Loc" | "FileId" | "Some" | "None")
        {
            continue;
        }
        if !out.is_empty() {
            out.push('/');
        }
        out.push_str(part);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chain() -> Chain {
        Chain {
            path: b"/src/a.h".to_vec(),
            lo: 10,
            hi: 14,
            name: "a::f".to_owned(),
            links: vec![
                Link::refused(Step::Landing, "crossing:declarative"),
                Link::new(Step::P0, Outcome::Admitted),
                Link {
                    step: Step::SplitSession,
                    outcome: Outcome::Refused("Landing/Stringized".to_owned()),
                    subject: "ns::g".to_owned(),
                },
                Link::new(Step::Declarator, Outcome::BlockedBy(Step::SplitSession)),
            ],
        }
    }

    /// `spec/harness.md` §6.6: the worker's chain lines read back as written.
    #[test]
    fn requal_chains_round_trip() {
        let c = chain();
        assert_eq!(decode(&encode(std::slice::from_ref(&c))).unwrap(), vec![c]);
        assert!(decode(b"/a\tx\t1\tn\n").is_err());
        assert!(decode(b"/a\t1\t2\tn\tstep=nope;outcome=admitted\n").is_err());
    }

    /// The signature lists the links that did not admit, in order.
    #[test]
    fn requal_chains_signature_skips_admitted_links() {
        assert_eq!(
            chain().signature(),
            "landing=refused:crossing:declarative > split_session=refused:Landing/Stringized \
             > declarator=blocked_by:split_session"
        );
        let mut line = Vec::new();
        write_line(&chain(), 2, &["k1".to_owned()], true, &mut line);
        let line = String::from_utf8(line).unwrap();
        assert!(line.starts_with("chain\t/src/a.h\t10\t14\ta::f\tobs=2\tpins=k1\tblocking=true\t"));
        assert!(line.contains("\tstep=declarator;outcome=blocked_by:split_session;"));
    }

    #[test]
    fn requal_chains_kiln_reason_drops_unit_ids() {
        assert_eq!(kiln_reason("Landing(Stringized)"), "Landing/Stringized");
        assert_eq!(kiln_reason("QualifierIsMacro(Symbol(12))"), "QualifierIsMacro");
        assert_eq!(
            kiln_reason("Unchanged(CLanguageLinkage(DeclId(3)))"),
            "Unchanged/CLanguageLinkage"
        );
    }
}
