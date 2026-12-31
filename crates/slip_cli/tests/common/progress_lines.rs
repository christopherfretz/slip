//! The lines that a run writes about its steps (`spec/landed/migrate/WP-1009.md`). The
//! tests of `migrate run` and of `rename` share this.

/// Whether `line` is there because of the time alone: a step says every 30 s how far it is
/// (§2), and names a job that has run for 60 s (§3). How many there are is the machine's.
pub fn by_the_clock(line: &str) -> bool {
    let Some((_, said)) = line.split_once("] ") else { return false };
    said.starts_with("still running after ")
        || (said.starts_with(|c: char| c.is_ascii_digit()) && said.contains(" s, top process "))
}

/// §2, §3: a line of the clock is left out of a comparison, and no other line of a step is.
#[test]
fn wp1057_only_a_line_of_the_clock_is_by_the_clock() {
    for line in [
        "slip: [survey] 1 of 2, 0 running, 30 s, top process 5 MiB",
        "slip: [plain map] still running after 60 s: /a.cpp",
    ] {
        assert!(by_the_clock(line), "{line}");
    }
    for line in [
        "slip: [survey] start: 2 units",
        "slip: [survey] done: 2 units, 30.0 s, top process 5 MiB",
        "slip: [fold 1] 3 movers, 0 stayers, x",
    ] {
        assert!(!by_the_clock(line), "{line}");
    }
}
