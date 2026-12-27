// k35 <blobs dir> < list of blob ids: prints kind 1 entities and kind 7/35 rows
use slip_model::migrate::*;
use std::io::BufRead;
fn main() {
    let d = std::env::args().nth(1).unwrap();
    for id in std::io::stdin().lock().lines() {
        let id = id.unwrap();
        let b = std::fs::read(format!("{d}/{id}")).unwrap();
        let Ok(blob) = FactBlob::from_bytes(&b) else { continue };
        let file = String::from_utf8_lossy(&blob.file).into_owned();
        for r in &blob.rows {
            if r.kind == FACT_KIND_LOOKUP_HOLDS || r.kind == FACT_KIND_ORDINARY_LOOKUP {
                let f = LookupHoldsFact::from_bytes(&r.payload).unwrap();
                for h in f.rows {
                    let rs: Vec<String> = h.routes.iter().map(|x| format!("{:?}={:?}", x.kind, x.found)).collect();
                    println!("{}\t{file}\t{:?}\t{}\t{:?}\t{}", r.kind, h.class, h.site, h.holder, rs.join(" ; "));
                }
            }
        }
    }
}
