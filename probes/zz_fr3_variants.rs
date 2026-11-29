//! FR3 variant probes (untracked; zz_, deleted before commit).
#![allow(clippy::all, unused)]

use slip_digest::claims::{Checker, ClaimUnit};
use slip_kiln::snippet::{Extra, Snippet, parse_with_pp_record};
use slip_model::claims::{AssumedSite, AssumedValue, BytePlace, ClaimKind, LogicalOp, TypedClaim};
use slip_model::declared::Declared;
use slip_verify::claims::ClaimOutcome;

use AssumedValue::{Bool as B, Signed as S, Unsigned as U};

fn nth(src: &str, needle: &str, n: usize) -> BytePlace {
    let mut start = 0usize;
    for i in 0..=n {
        let rel =
            src[start..].find(needle).unwrap_or_else(|| panic!("occ {i} of {needle:?} in\n{src}"));
        let pos = start + rel;
        if i == n {
            return BytePlace::new(b"t.cpp", pos as u64, (pos + needle.len()) as u64);
        }
        start = pos + needle.len();
    }
    unreachable!()
}
fn cst(p: BytePlace, v: AssumedValue) -> TypedClaim {
    TypedClaim { kind: ClaimKind::Constant(v), place: p, assumed: vec![] }
}
fn dec(p: BytePlace, v: bool) -> TypedClaim {
    TypedClaim { kind: ClaimKind::Decided(v), place: p, assumed: vec![] }
}
fn neu(p: BytePlace, op: LogicalOp) -> TypedClaim {
    TypedClaim { kind: ClaimKind::Neutral(op), place: p, assumed: vec![] }
}
fn short(o: &ClaimOutcome) -> String {
    match o {
        ClaimOutcome::Proved(_) => "PROVED".to_owned(),
        o => format!("{o:?}").chars().take(260).collect(),
    }
}
fn run(name: &str, src: &str, claims: Vec<(String, TypedClaim)>) {
    let snippet = Snippet { files: &[("t.cpp", src)], main: "t.cpp", include: &[], std: "c++20" };
    let d = Declared::none();
    let r = parse_with_pp_record(&snippet, &Extra::default(), |parsed| {
        if parsed.errors != 0 {
            return format!("PARSE ERRORS: {}", parsed.diagnostics);
        }
        let mut c = Checker::new(ClaimUnit::from_parsed(parsed));
        let mut s = String::new();
        for (label, cl) in &claims {
            let out = c.check_claim(cl, &d, None);
            s.push_str(&format!("  [{label}] {:?} -> {}\n", cl.kind, short(&out)));
        }
        s
    });
    println!(
        "=== {name}:\n{}",
        match r {
            Ok(s) => s,
            Err(e) => format!("ERR/PANIC: {e}"),
        }
    );
}

const PRE: &str = "struct S1 { int a; int b; };\nstruct S2 { int a; int b; };\nconstexpr int s2c = sizeof(S2);\n\
struct BF { int a : 3; int b : 30; };\nstruct E {};\nstruct VB : virtual S1 {};\n\
typedef int V4 __attribute__((vector_size(16)));\ntemplate <class T> struct Id { using type = T; };\n\
#define SZ(T) sizeof(T)\n#define AL(T) alignof(T)\n";

#[test]
fn v_wa1_types() {
    // (label, type, decltype var decl, sizeof, alignof)
    let cases: &[(&str, &str, u64, u64)] = &[
        ("uncached record", "S1", 8, 4),
        ("cached record", "S2", 8, 4),
        ("bit-field record", "BF", 8, 4),
        ("empty record", "E", 1, 1),
        ("virtual base", "VB", 16, 8),
        ("_BitInt(8)", "_BitInt(8)", 1, 1),
        ("_BitInt(65)", "_BitInt(65)", 16, 8),
        ("_BitInt(129)", "_BitInt(129)", 24, 8),
        ("_BitInt(8)[3]", "_BitInt(8)[3]", 3, 1),
        ("vector", "V4", 16, 16),
        ("long double", "long double", 16, 16),
        ("__int128", "__int128", 16, 16),
        ("int&", "int&", 4, 4),
        ("S1&", "S1&", 8, 4),
        ("S2&", "S2&", 8, 4),
        ("S1[3]", "S1[3]", 24, 4),
        ("S2[3]", "S2[3]", 24, 4),
        ("int[4]", "int[4]", 16, 4),
    ];
    let mut src = String::from(PRE);
    let mut claims = Vec::new();
    let mut bodies = Vec::new();
    for (i, (label, ty, sz, al)) in cases.iter().enumerate() {
        if let Some(at) = ty.find('[') {
            src.push_str(&format!("typedef {} Td{i}{};\n", &ty[..at], &ty[at..]));
        } else {
            src.push_str(&format!("typedef {ty} Td{i};\n"));
        }
        let decl_ty = if ty.ends_with("[3]") || ty.ends_with("[4]") {
            let (b, n) = ty.split_at(ty.find('[').unwrap());
            format!("extern {b} dv{i}{n};\n")
        } else if ty.ends_with('&') {
            format!("extern {ty} dv{i};\n")
        } else {
            format!("extern {ty} dv{i};\n")
        };
        src.push_str(&decl_ty);
        for (op, mac, v) in [("sizeof", "SZ", *sz), ("alignof", "AL", *al)] {
            for (sp, e) in [
                ("direct", format!("{op}({ty})")),
                ("typedef", format!("{op}(Td{i})")),
                ("template arg", format!("{op}(Id<{ty}>::type)")),
                ("decltype", format!("{op}(decltype(dv{i}))")),
                ("macro", format!("{mac}({ty})")),
            ] {
                let fname = format!("f{i}_{op}_{}", sp.replace(' ', "_"));
                bodies.push(format!("unsigned long {fname}() {{ return {e}; }}\n"));
                claims.push((format!("{label} {op} {sp} (clang {v})"), fname, e, v));
            }
        }
    }
    for b in &bodies {
        src.push_str(b);
    }
    let cl = claims
        .into_iter()
        .map(|(l, fname, e, v)| {
            let needle = format!("{fname}() {{ return {e};");
            let p = nth(&src, &needle, 0);
            let lo = p.lo + (needle.len() - e.len() - 1) as u64;
            (l, cst(BytePlace::new(b"t.cpp", lo, lo + e.len() as u64), U(v)))
        })
        .collect();
    run("WA1 sizeof/alignof constant claims (value = clang's)", &src, cl);
}

#[test]
fn v_wa1_other() {
    let s = format!(
        "{PRE}typedef S1 TS1;\ntypedef S2 TS2;\nextern S1 o1;\n\
         unsigned long a() {{ return __builtin_offsetof(S1, b); }}\n\
         unsigned long b() {{ return __builtin_offsetof(S2, b); }}\n\
         unsigned long c() {{ return __builtin_offsetof(TS1, b); }}\n\
         unsigned long d() {{ return __builtin_offsetof(Id<S2>::type, b); }}\n\
         int f1() {{ if (sizeof(S1) == 8) return 1; return 2; }}\n\
         int f2() {{ if (sizeof(S2) == 8) return 1; return 2; }}\n\
         int f3() {{ if (alignof(o1) == 4) return 1; return 2; }}\n\
         alignas(16) int av;\nint f4() {{ if (alignof(av) == 16) return 1; return 2; }}\n\
         typedef int I16 __attribute__((aligned(16)));\nint f5() {{ if (alignof(I16) == 16) return 1; return 2; }}\n\
         constexpr unsigned long sz1() {{ return sizeof(S1); }}\nint f6() {{ if (sz1() == 8) return 1; return 2; }}\n\
         constexpr unsigned long sz2() {{ return sizeof(S2); }}\nint f7() {{ if (sz2() == 8) return 1; return 2; }}\n\
         int f8() {{ if (sizeof(o1.a) == 4) return 1; return 2; }}\n\
         int f9() {{ if (sizeof o1 == 8) return 1; return 2; }}\n\
         int f10() {{ if (__alignof(double) == 8) return 1; return 2; }}\n\
         int f11() {{ if (__alignof(S2) == 4) return 1; return 2; }}\n\
         int f12() {{ if (sizeof(int S1::*) == 8) return 1; return 2; }}\n\
         int f13() {{ if (sizeof(void (S1::*)()) == 16) return 1; return 2; }}\n\
         enum EC : short {{ ec }};\nint f14() {{ if (alignof(EC) == 2) return 1; return 2; }}\n\
         enum __attribute__((aligned(8))) EA : char {{ ea }};\nint f15() {{ if (alignof(EA) == 8) return 1; return 2; }}\n"
    );
    let mut cl = Vec::new();
    for (l, e, v) in [
        ("offsetof uncached", "__builtin_offsetof(S1, b)", 4u64),
        ("offsetof cached", "__builtin_offsetof(S2, b)", 4),
        ("offsetof uncached via typedef", "__builtin_offsetof(TS1, b)", 4),
        ("offsetof cached via template arg", "__builtin_offsetof(Id<S2>::type, b)", 4),
    ] {
        cl.push((format!("{l} (clang {v})"), cst(nth(&s, e, 0), U(v))));
    }
    for c in [
        "sizeof(S1) == 8",
        "sizeof(S2) == 8",
        "alignof(o1) == 4",
        "alignof(av) == 16",
        "alignof(I16) == 16",
        "sz1() == 8",
        "sz2() == 8",
        "sizeof(o1.a) == 4",
        "sizeof o1 == 8",
        "__alignof(double) == 8",
        "__alignof(S2) == 4",
        "sizeof(int S1::*) == 8",
        "sizeof(void (S1::*)()) == 16",
        "alignof(EC) == 2",
        "alignof(EA) == 8",
    ] {
        cl.push((format!("decided(true) {c} (clang true)"), dec(nth(&s, c, 0), true)));
    }
    run("WA1 offsetof and conditions", &s, cl);
    let s = "struct S1 { int a; int b; };\nstruct S3 { int a; int b; };\nconstexpr unsigned long sz1() { return sizeof(S1); }\n\
             unsigned long f() { return sz1(); }\nunsigned long g() { return __builtin_offsetof(S3, b); }\n\
             constexpr unsigned long sz3() { return sizeof(S3); }\nunsigned long h() { return sz3(); }\n";
    run(
        "WA1 callee body (S1 uncached) and isolated offsetof (S3)",
        s,
        vec![
            ("cst sz1() 8".into(), cst(nth(s, "sz1()", 1), U(8))),
            ("cst offsetof(S3, b) 4".into(), cst(nth(s, "__builtin_offsetof(S3, b)", 0), U(4))),
            ("cst sz3() 8 (S3 cached by offsetof?)".into(), cst(nth(s, "sz3()", 1), U(8))),
        ],
    );
    let s = "struct Inc;\nunsigned long f() { return sizeof(Inc); }\n";
    run(
        "WA1 incomplete record (clang: error)",
        s,
        vec![("sizeof(Inc)".into(), cst(nth(s, "sizeof(Inc)", 0), U(0)))],
    );
    let s = "struct Inc;\nunsigned long f() { return alignof(Inc); }\n";
    run(
        "WA1 incomplete record alignof (clang: error)",
        s,
        vec![("alignof(Inc)".into(), cst(nth(s, "alignof(Inc)", 0), U(0)))],
    );
    let s = "struct S1 { int a; int b; };\nstruct S2 { int a; int b; };\nconstexpr int s2c = sizeof(S2);\n\
             int f1() { if (__datasizeof(S1) == 8) return 1; return 2; }\n\
             int f2() { if (__datasizeof(S2) == 8) return 1; return 2; }\n\
             int f3() { if (__builtin_bit_cast(unsigned, 1.0f) == 0x3f800000u) return 1; return 2; }\n\
             int f4() { if (__builtin_bit_cast(unsigned long, S2{1, 2}) == 0x200000001ul) return 1; return 2; }\n\
             int f5() { if (__has_unique_object_representations(S1)) return 1; return 2; }\n\
             int f6() { if (__has_unique_object_representations(int)) return 1; return 2; }\n\
             int f7() { if (__is_layout_compatible(S1, S2)) return 1; return 2; }\n\
             int f8() { if (__builtin_bit_cast(unsigned char, (_BitInt(8))1) == 1) return 1; return 2; }\n";
    let mut cl = Vec::new();
    for c in [
        "__datasizeof(S1) == 8",
        "__datasizeof(S2) == 8",
        "__builtin_bit_cast(unsigned, 1.0f) == 0x3f800000u",
        "__builtin_bit_cast(unsigned long, S2{1, 2}) == 0x200000001ul",
        "__has_unique_object_representations(S1)",
        "__has_unique_object_representations(int)",
        "__is_layout_compatible(S1, S2)",
        "__builtin_bit_cast(unsigned char, (_BitInt(8))1) == 1",
    ] {
        cl.push((format!("decided(true) {c} (clang true)"), dec(nth(s, c, 0), true)));
    }
    run("WA1 datasizeof/bit_cast/traits", s, cl);
}

#[test]
fn v_wa2() {
    // `&&` / `||` operands, three contexts each.
    let pre = "constexpr bool K = true;\nconstexpr bool NK = false;\nint xi = 5;\nint* xp = &xi;\nenum En { e0, e1 };\nEn xe = e1;\nbool xb = true;\n";
    let mut s = String::from(pre);
    let mut cl = Vec::new();
    let mut n = 0;
    for (ty, v) in [("int", "xi"), ("pointer", "xp"), ("enum", "xe"), ("bool", "xb")] {
        for (op, neutral, lop) in [("&&", "K", LogicalOp::And), ("||", "NK", LogicalOp::Or)] {
            let e = format!("{neutral} {op} {v}");
            for ctx in ["eval", "sizeof", "decltype", "if", "return-bool"] {
                n += 1;
                let line = match ctx {
                    "eval" => format!("int g{n}() {{ int r = {e}; return r; }}\n"),
                    "sizeof" => format!("unsigned long g{n}() {{ return sizeof({e}); }}\n"),
                    "decltype" => {
                        format!("int g{n}() {{ decltype({e}) r = 0; return sizeof(r); }}\n")
                    }
                    "if" => format!("int g{n}() {{ if ({e}) return 1; return 2; }}\n"),
                    _ => format!("bool g{n}() {{ return {e}; }}\n"),
                };
                s.push_str(&line);
                let needle = format!("g{n}() ");
                let at = s.find(&needle).unwrap();
                let rel = s[at..].find(&e).unwrap() + at;
                cl.push((
                    format!("{op} {ty} {ctx}"),
                    neu(BytePlace::new(b"t.cpp", rel as u64, (rel + neutral.len()) as u64), lop),
                ));
            }
        }
    }
    run("WA2 && / || neutrals (clang: kept type int/ptr/enum differs from bool)", &s, cl);

    // `?:` branches.
    let pre = "constexpr bool K = true;\nint x = 5, y = 6;\nunsigned u = 7;\ndouble dd = 2.5;\nchar ch = 'a';\n\
               struct B { int f : 3; int g : 3; int h; };\nB bb{1, 2, 3};\nint arr[3];\nint* p = arr;\n\
               struct C { int v; };\nC c1{1}, c2{2};\nC mk();\nint pr();\nconst int cx = 1, cy = 2;\n";
    let mut s = String::from(pre);
    let mut cl = Vec::new();
    let mut n = 0;
    for (label, e) in [
        ("int/unsigned", "K ? x : u"),
        ("int/double", "K ? x : dd"),
        ("char/int", "K ? ch : x"),
        ("lvalue/prvalue", "K ? x : pr()"),
        ("lvalue/prvalue literal", "K ? x : 1"),
        ("two lvalues", "K ? x : y"),
        ("two const lvalues", "K ? cx : cy"),
        ("bit-field/lvalue", "K ? bb.f : x"),
        ("bit-field/bit-field", "K ? bb.f : bb.g"),
        ("bit-field/prvalue", "K ? bb.f : 1"),
        ("member/member", "K ? bb.h : x"),
        ("array decay", "K ? arr : p"),
        ("class lvalues", "K ? c1 : c2"),
        ("class lvalue/prvalue", "K ? c1 : mk()"),
        ("prvalue/prvalue same", "K ? 1 : 2"),
    ] {
        let is_class = label.starts_with("class");
        let is_ptr = label == "array decay";
        for ctx in ["eval", "sizeof", "decltype", "if", "assign", "return"] {
            if (is_class && matches!(ctx, "if"))
                || (label.starts_with("bit-field/")
                    && label != "bit-field/prvalue"
                    && ctx == "sizeof")
                || (is_ptr && ctx == "decltype")
            {
                continue;
            }
            n += 1;
            let line = match (ctx, is_class, is_ptr) {
                ("eval", true, _) => format!("int h{n}() {{ C r = {e}; return r.v; }}\n"),
                ("eval", _, true) => format!("int h{n}() {{ int* r = {e}; return *r; }}\n"),
                ("eval", _, _) => format!("int h{n}() {{ int r = {e}; return r; }}\n"),
                ("sizeof", _, _) => format!("unsigned long h{n}() {{ return sizeof({e}); }}\n"),
                ("decltype", true, _) => {
                    format!("int h{n}() {{ decltype({e}) r = c1; return sizeof(r); }}\n")
                }
                ("decltype", _, _) => {
                    format!("int h{n}() {{ int z = 0; decltype({e}) r = z; return sizeof(r); }}\n")
                }
                ("if", _, _) => format!("int h{n}() {{ if ({e}) return 1; return 2; }}\n"),
                ("assign", true, _) => format!("int h{n}() {{ C r{{0}}; r = {e}; return r.v; }}\n"),
                ("assign", _, true) => format!("int h{n}() {{ int* r; r = {e}; return *r; }}\n"),
                ("assign", _, _) => format!("int h{n}() {{ int r; r = {e}; return r; }}\n"),
                (_, true, _) => format!("C h{n}() {{ return {e}; }}\n"),
                (_, _, true) => format!("int* h{n}() {{ return {e}; }}\n"),
                _ => format!("int h{n}() {{ return {e}; }}\n"),
            };
            s.push_str(&line);
            let needle = format!("h{n}() ");
            let at = s.find(&needle).unwrap();
            let rel = s[at..].find(e).unwrap() + at;
            cl.push((
                format!("?: {label} [{e}] {ctx}"),
                dec(BytePlace::new(b"t.cpp", rel as u64, rel as u64 + 1), true),
            ));
        }
    }
    run("WA2 ?: decided(true) on K", &s, cl);

    // Locals: implicit move on `return x;`.
    let s = "constexpr bool K = true;\nstruct M { M(); M(const M&); M(M&&); int v; };\n\
             M f() { M a, b; return K ? a : b; }\nint g() { int a = 1, b = 2; return K ? a : b; }\n\
             int h() { int a = 1, b = 2; decltype(K ? a : b) r = a; return r; }\n\
             M f2() { M a, b; return (K ? (a) : b); }\nint& g2(int& a, int& b) { return K ? a : b; }\n\
             void t() { M a, b; throw K ? a : b; }\n";
    run(
        "WA2 locals (return implicit move; decltype of id-expression)",
        s,
        vec![
            ("class local return".into(), dec(nth(s, "K", 1), true)),
            ("int local return".into(), dec(nth(s, "K", 2), true)),
            ("int local decltype".into(), dec(nth(s, "K", 3), true)),
            ("class local return parenthesized".into(), dec(nth(s, "K", 4), true)),
            ("int& return".into(), dec(nth(s, "K", 5), true)),
            ("throw class local".into(), dec(nth(s, "K", 6), true)),
        ],
    );

    let s = "constexpr bool K = true;\nstruct Cv { operator int() const; };\nCv cv;\n\
             struct C { int v; C(int); C(const C&); C& operator=(const C&); C& operator=(C&&); };\nC c1{1};\nC mk();\n\
             int f() { int r = K ? cv : 1; return r; }\nint g() { auto r = K ? cv : 1; return r; }\n\
             void h() { C r{0}; r = K ? c1 : mk(); }\nvoid i() { C r = K ? c1 : mk(); }\nvoid j() { C r = K ? 5 : mk(); }\n";
    run(
        "WA2 user conversions and class copies",
        s,
        vec![
            ("int r = K ? cv : 1".into(), dec(nth(s, "K", 1), true)),
            ("auto r = K ? cv : 1".into(), dec(nth(s, "K", 2), true)),
            ("r = K ? c1 : mk()".into(), dec(nth(s, "K", 3), true)),
            ("C r = K ? c1 : mk()".into(), dec(nth(s, "K", 4), true)),
            ("C r = K ? 5 : mk()".into(), dec(nth(s, "K", 5), true)),
        ],
    );

    // The reviewer's d02.
    let s = "constexpr bool K = true;\nint x5 = 5;\nlong long z() { long long r = K ? -1 : 1u; return r; }\n\
             double d() { auto r = K ? 1 : 2.5; return r / 2; }\nint y() { int r = K && x5; return r; }\n\
             int w() { int r = !K || x5; return r; }\nunsigned long s() { return sizeof(K ? 'a' : 1); }\n";
    run(
        "d02",
        s,
        vec![
            ("?: -1 : 1u".into(), dec(nth(s, "K", 1), true)),
            ("?: 1 : 2.5".into(), dec(nth(s, "K", 2), true)),
            ("K && x5".into(), neu(nth(s, "K", 3), LogicalOp::And)),
            ("!K || x5".into(), neu(nth(s, "!K", 0), LogicalOp::Or)),
            ("sizeof(K ? 'a' : 1)".into(), dec(nth(s, "K", 5), true)),
        ],
    );
}
