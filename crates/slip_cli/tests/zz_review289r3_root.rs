// x21: an integration-test crate root (mod-rs): #[path] inside an inline module resolves
// from tests/<inline>/, not tests/zz_review289r3_root/<inline>/.
mod x21outer {
    #[path = "../../src/zz_review289r3dir/pathmod3.rs"]
    mod x21;
}
