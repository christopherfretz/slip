//! Throwaway: print the lookup-hold rows of a directory of fact blobs.
use slip_model::migrate::*;
fn main() {
    let u = |r: &UnitRef| match r { UnitRef::Keyed(k) => k.to_string(), UnitRef::Pinned => "pinned".into(), UnitRef::Fixed => "fixed".into() };
    let (mut ok, mut bad) = (0, 0);
    for e in std::fs::read_dir(std::env::args().nth(1).unwrap()).unwrap() {
        let b = std::fs::read(e.unwrap().path()).unwrap();
        let Ok(f) = FactBlob::from_bytes(&b) else { bad += 1; continue };
        ok += 1;
        let file = String::from_utf8_lossy(&f.file).into_owned();
        for r in &f.rows {
            let (t, fact) = if r.kind == FACT_KIND_LOOKUP_HOLDS { ("hold", LookupHoldsFact::from_bytes(&r.payload)) }
                else if r.kind == FACT_KIND_ORDINARY_LOOKUP { ("ord", LookupHoldsFact::from_ordinary_lookup_bytes(&r.payload)) } else { continue };
            for h in fact.unwrap().rows {
                let rs: Vec<String> = h.routes.iter().map(|x| match &x.kind {
                    RouteKind::AdlNs { bringers } => format!("adl:{}:{}", u(&x.found), bringers.iter().map(&u).collect::<Vec<_>>().join(",")),
                    RouteKind::OrdNs => format!("ord:{}:", u(&x.found)),
                    RouteKind::OrdUdir { directives } => format!("udir:{}:{}", u(&x.found), directives.iter().map(&u).collect::<Vec<_>>().join(",")),
                }).collect();
                println!("{t}\t{}\t{file}\t{}\t{}\t{}", h.class.name(), h.site, h.holder.as_ref().map_or("-".into(), &u), rs.join(" "));
            }
        }
    }
    eprintln!("blobs {ok} other {bad}");
}
