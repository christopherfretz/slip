#![forbid(unsafe_code)]
use kiln_driver::front_end::{FrontEndOptions, run_front_end};
use kiln_driver::outcome::{OutcomeMap, compare, unit_outcome};

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let report = run_front_end("kiln++", &args, FrontEndOptions::default(), |fe| {
        unit_outcome(fe, OutcomeMap::Identity)
    }).unwrap();
    assert!(report.first_error.is_none(), "{:?}", report.first_error);
    let source = report.value.expect("missing unit");
    println!("unit {:?}", source.unit);
    println!("self {:?}", compare(&source, &source).unit);
}
