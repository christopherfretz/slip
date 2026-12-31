//! Probe: what the bound keeps, and that a held answer outlives a change of the reader.
use super::*;

/// `WP-1048.md` §1: "the answers of the last 8 movements are kept, and more only if one
/// call asked for more". After one call of 40, then 8 single ones, this many are held.
#[test]
fn zz_after_a_call_of_forty_forty_eight_movements_are_held() {
    let asked: &[(u8, &[u32])] = &[(0, &[1])];
    let mut table = Table::new();
    let many: Vec<[u8; 2]> = (0..40).map(|n| [n, 250]).collect();
    let images: Vec<_> = many.iter().map(|live| (&live[..], asked)).collect();
    table.ask(&images);
    for n in 0..30_u8 {
        table.ask(&[(&[n, 1], asked)]);
    }
    assert_eq!(table.held.movements.len(), 48, "largest call + 8");
}

/// Nine movements stay after single calls, not eight.
#[test]
fn zz_after_single_calls_nine_movements_are_held() {
    let asked: &[(u8, &[u32])] = &[(0, &[1])];
    let mut table = Table::new();
    table.ask(&[(&[100], asked)]);
    for n in 0..8_u8 {
        table.ask(&[(&[n], asked)]);
    }
    let calls = table.calls.len();
    table.ask(&[(&[100], asked)]);
    assert_eq!(table.calls.len(), calls, "the ninth last is still held");
}

/// The reader reads other bytes now; the held answer is taken without a new read.
#[test]
fn zz_a_held_answer_is_used_although_a_new_read_would_find_other_files() {
    let asked: &[(u8, &[u32])] = &[(0, &[1])];
    let mut table = Table::new();
    let first = table.ask(&[(&[1], asked)]);
    table.now = Some(Digest([7; 32]));
    assert_eq!(table.ask(&[(&[1], asked)]), first);
    assert_eq!(table.calls.len(), 1);
}
