//! Review probe: a pin request deferred behind a queued import leaves
//! no row in the report that names the request or what blocked it.
use super::*;
use slip_model::migrate::MigrateRule;

const SITE_KEY: Digest = Digest([21; 32]);

fn judge(p: &mut Projection, cx: Context<'_>, live: &BTreeSet<Digest>, round: u64, batch: &Batch) {
    let mut blame = blame::Round::default();
    for site in batch.failures.keys() {
        blame.binding(site.clone(), false);
    }
    blame.units.clone_from(&batch.units);
    p.observe_judgment(
        1,
        cx.table,
        &[],
        live,
        &publication_tests::checked(),
        &publication::Verdict { verify_round: round, checked: true, ..Default::default() },
        &BTreeSet::new(),
        &mut blame,
        Digest([round as u8; 32]),
    );
}

#[test]
fn zz_review_deferred_pin_leaves_no_report_row() {
    let (mut p, mut table, at, mut live) = physical_tests::wrap_and_forwarder();
    table.anchors.clear();
    live.insert(SITE_KEY);
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &table, rule: &rule };
    let pin_at = site(b"/pin", 2, 3);
    let mut claims = Proposals::default();
    claims.observe(pin_at.clone(), &[SITE_KEY], Reason::None);
    p.ladders.sites.extend(claims.reduce(|_, _| Base { rank: u32::MAX, start: false }).sites);
    let pins = Batch { failures: BTreeMap::from([(pin_at, "binding")]), ..Batch::default() };
    let import = Batch { failures: BTreeMap::from([(at, "diagnostic")]), ..Batch::default() };
    let mut transition = Transition::default();
    judge(&mut p, cx, &live, 1, &import);
    assert!(transition.apply(&mut p, &import, 1, cx, &live));
    let pending = std::mem::take(&mut p.trace.ledger.audit.pending);
    p.trace.decisions.schedule.enqueue(2, &pending);
    let records = p.trials.records.len();
    let elements = p.trace.ledger.audit.elements.len();
    let explain = p.explain.len();
    p.blame.push(json_obj(vec![]));
    judge(&mut p, cx, &live, 3, &pins);
    assert!(!transition.apply(&mut p, &pins, 3, cx, &live));
    // The request was deferred (internal flag only) ...
    assert!(p.waiting_for_pins);
    // ... and nothing a reader of the report sees records it.
    assert_eq!(p.trials.records.len(), records, "a repair row was written");
    assert_eq!(p.trace.ledger.audit.elements.len(), elements, "an element was created");
    assert_eq!(p.explain.len(), explain, "an explain row was written");
    assert!(p.evidence.is_empty());
    let pass = p.blame.last().unwrap();
    for field in ["pins", "attempts"] {
        assert!(pass.get(field).and_then(Value::as_array).is_none_or(|a| a.is_empty()), "{field}");
    }
    let text = format!("{pass:?}");
    assert!(!text.contains("defer") && !text.contains("waiting"), "{text}");
}
