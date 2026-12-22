//! Replay a retained map.1 observer, or exercise the reduced initializer.
use slip_kiln::kiln::{
    ast::{ExprId, NsCounterfactual, StringLitId, expr::ExprKind},
    requal::{RequalSession, stringized_literal_holders},
};
use slip_kiln::{
    ParseOptions, Unit, parse_observer_with,
    snippet::{self, Extra, Snippet},
};
use slip_model::{Digest, Phase, Plan, Shard, Status};
use std::{fs, path::PathBuf};
fn report(unit: &Unit<'_>) -> Result<Vec<String>, String> {
    let ast = unit.ast();
    let pp = unit.pp_record().ok_or("missing pp")?;
    let session = RequalSession::new(ast, unit.sm(), pp, &NsCounterfactual::NONE);
    let mut rows = Vec::new();
    for raw in 1..=ast.exprs.len() {
        let expr = ExprId::new(raw as u32);
        let e = ast.exprs.get(expr);
        if e.kind() != ExprKind::StringLiteral {
            continue;
        }
        let value =
            String::from_utf8_lossy(ast.strings.get(StringLitId::try_new(e.a()).unwrap()).1);
        if !value.contains("hashWithBuilder")
            || !value.contains("StringRef")
            || !value.contains("123")
        {
            continue;
        }
        let proof = stringized_literal_holders(&session, expr);
        rows.push(format!("{expr:?} {value:?} {proof:?}"));
    }
    if rows.is_empty() {
        return Err("target literal absent".into());
    }
    Ok(rows)
}
fn reduced() -> Result<(), Box<dyn std::error::Error>> {
    for root in ["llvm", "mason"] {
        for form in ["condition", "standalone"] {
            let body = if form == "condition" {
                "if (const Result ar = EqHelper::Compare(#a,#b,a,b)) {} else {}"
            } else {
                "EqHelper::Compare(#a,#b,a,b)"
            };
            let src=r#"
namespace ROOT {struct StringRef { StringRef(const char*); };}
namespace std {struct string { string(const char*); };}
struct Result { operator bool() const; };
struct EqHelper { template<typename A,typename B> static Result Compare(const char*,const char*,const A&, const B&); };
template<int HE, typename S> int hashWithBuilder(S);
#define EXPECT_EQ(a,b) BODY
template<int HE> struct Test {void TestBody(){ EXPECT_EQ(hashWithBuilder<HE>(std::string("123")), hashWithBuilder<HE>(ROOT::StringRef("123"))); }};
void run() {Test<0>().TestBody(); Test<1>().TestBody(); Test<2>().TestBody(); Test<3>().TestBody(); Test<4>().TestBody(); Test<5>().TestBody();}
"#.replace("ROOT",root).replace("BODY",body);
            let files = [("a.cpp", src.as_str())];
            let snippet = Snippet {
                files: &files,
                main: "a.cpp",
                include: &[""],
                std: "c++17",
            };
            snippet::parse_with_tables(&snippet, &Extra::default(), |p| {
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                for row in report(p.unit()).unwrap() {
                    println!("{root} {form} {row}");
                }
            })
            .unwrap();
        }
    }
    Ok(())
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() == 1 {
        return reduced();
    }
    if args.len() != 3 {
        return Err("usage: wp526_holders MIGRATE_STORE OBSERVER_HEX".into());
    }
    let root = PathBuf::from(&args[1]);
    let reader = Digest::from_hex(&args[2]).ok_or("invalid reader id")?;
    let mut plans = Vec::new();
    for entry in fs::read_dir(root.join("plans"))? {
        let file = entry?.path();
        if file.extension().and_then(|s| s.to_str()) != Some("plan") {
            continue;
        }
        let shard = root
            .join("shards")
            .join(file.file_stem().unwrap())
            .join("map.1")
            .join(format!("{reader}.shard"));
        if shard.exists() {
            plans.push((file, shard));
        }
    }
    if plans.len() != 1 {
        return Err(format!("expected one matching map.1 plan, got {}", plans.len()).into());
    }
    let (p, s) = plans.pop().unwrap();
    let (plan, id) = Plan::from_bytes_with_id(&fs::read(&p)?)?;
    if p.file_stem().unwrap() != id.to_string().as_str() {
        return Err("plan id mismatch".into());
    }
    let observer = plan
        .observers
        .iter()
        .find(|o| o.id == reader)
        .ok_or("observer absent from plan")?;
    let old = Shard::from_bytes(&fs::read(&s)?)?;
    if observer.command.observer_id() != reader
        || old.observer != reader
        || old.phase != Phase::Map
        || old.round != 1
        || old.outcome.status != Status::Ok
    {
        return Err("wrong or failed map.1 shard".into());
    }
    let inputs = old.inputs.as_ref().ok_or("no recorded pre-inputs")?;
    let mut opt = ParseOptions::default();
    opt.written = true;
    opt.pp_record = true;
    opt.odr_uses = true;
    opt.lookups = old.negatives.is_some();
    opt.resolve_skipped_includes = root.join("placement-hazards.1").exists();
    let (new, result) = parse_observer_with(observer, Phase::Map, 1, opt, |unit| report(unit))?;
    if new.outcome.status != Status::Ok || new.inputs != old.inputs {
        return Err(format!(
            "pre-image replay mismatch: {:?}, expected {} inputs got {}",
            new.outcome,
            inputs.len(),
            new.inputs.as_ref().map_or(0, Vec::len)
        )
        .into());
    }
    let rows = result.ok_or("no replay")??;
    eprintln!(
        "plan={id} observer={reader} matched_inputs={} command_id=ok paths_and_digests=ok rows={}",
        inputs.len(),
        rows.len()
    );
    for row in rows {
        println!("{row}");
    }
    Ok(())
}
