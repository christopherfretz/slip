//! The operand references of a template as the front end's own analysis finds
//! them, with the join test of `linker_text.rs`: the same answers on the
//! templates of its unit tests, but for a lone `%`, which is no template.
use slip_kiln::kiln::abi::Arch;
use slip_kiln::kiln::abi::asm::{AsmOperandCounts, AsmPiece, analyze_asm_string};

fn joins(template: &[u8]) -> bool {
    let joins = |byte: &u8| {
        byte.is_ascii_alphanumeric() || !byte.is_ascii() || b"_.$?%\"{|}".contains(byte)
    };
    let ops = AsmOperandCounts {
        outputs: 0,
        plus: 0,
        inputs: 16,
        labels: 0,
        names: &["a", "flag", "to"],
    };
    let Ok(pieces) = analyze_asm_string(Arch::X86_64, template, false, &ops) else { return true };
    pieces.iter().any(|p| {
        let AsmPiece::Operand { percent, end, .. } = *p else { return false };
        let before = (percent as usize).checked_sub(1).and_then(|i| template.get(i));
        before.is_some_and(joins) || template.get(end as usize).is_some_and(joins)
    })
}

#[test]
fn zz_the_front_end_finds_the_references() {
    for t in [
        "nop",
        "%0",
        "xchgq %%rbx, %q1\n\tcpuid\n\txchgq %%rbx, %q1",
        "lock; cmpxchg16b %1",
        "mrs %0, cntvct_el0",
        "ldxr %w0, [%1]\n\tstxr %w[flag], %w2, [%[to]]",
        "movl (%0), %k1; addl %1,(%0)",
        "call %P0@PLT",
        "%c0: .quad %c0-., %c[a]+8",
        "movq %%r8d, %%xmm0z",
        "1%=: jmp 1%=b",
        "%{%%k1%}",
        "%%",
    ] {
        assert!(!joins(t.as_bytes()), "{t}");
    }
    for t in [
        "%c0N6legacy1fEv",
        "%c0%c1N6legacy1fEv",
        "%c[a]ZN6legacy1fEv",
        "call _%P[a]",
        "\"%c0\" \"ZN6legacy1fEv\"",
        "%c0{Z|Z}N6legacy1fEv",
        "{ %c0|x}ZN6legacy1fEv",
        "{x| %c0}ZN6legacy1fEv",
        "%%%c0Z",
        "%=%c0Z",
        "%&Z",
    ] {
        assert!(joins(t.as_bytes()), "{t}");
    }
}
