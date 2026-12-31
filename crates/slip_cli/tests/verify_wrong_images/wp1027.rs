//! What section 49 of a verify shard (`spec/model.md` §8) stores of a template
//! whose name is longer than its 4,096 bytes.

use std::fs;

use slip_model::Shard;
use slip_model::hash::content_digest;

use super::{case_scratch::Scratch, common, fixtures, path_str, run};

/// The control `wp342/c1-control` with a copy of `Head_base` for each of the two
/// bases. Their names are equal in the first 4,200 bytes and more.
#[test]
fn wp1027_two_templates_that_are_equal_after_the_cut_stay_two_rows() {
    let control = fixtures().join("wp342/c1-control");
    let long = "H".repeat(4200);
    // The second pair is at the limit: `kit::`, these and `_a` are 4,096 bytes.
    let short = "H".repeat(4089);
    for (tag, stem, cut) in [("long", &long, true), ("short", &short, false)] {
        let work = Scratch::from_root(common::work_root, &format!("wp1027-{tag}")).unwrap();
        let [a, b] = ["_a", "_b"].map(|end| format!("{stem}{end}"));
        for side in ["pre", "post"] {
            let text = fs::read_to_string(control.join(side).join("a.cpp")).unwrap();
            let line = text.lines().find(|line| line.contains("struct Head_base ")).unwrap();
            let both = [&a, &b].map(|name| line.replace("Head_base", name)).join("\n");
            let text = text.replace(line, &both);
            let text = text.replace("Head_base<0", &format!("{a}<0"));
            let text = text.replace("Head_base<1", &format!("{b}<1"));
            assert!(!text.contains("Head_base"), "{text}");
            fs::create_dir(work.join(side)).unwrap();
            fs::write(work.join(side).join("a.cpp"), text).unwrap();
        }
        for file in ["rule", "std"] {
            fs::copy(control.join(file), work.join(file)).unwrap();
        }
        let result = run(path_str(&work), &work);
        assert_eq!(result.states, ["indeterminate_only", "mismatch", "verified_by_outcome"]);
        assert_eq!(result.tier, (1, 1));

        let plans = fs::read_dir(work.join("store/shards")).unwrap();
        let [plan] = &plans.map(|plan| plan.unwrap().path()).collect::<Vec<_>>()[..] else {
            panic!("one plan")
        };
        let shards = fs::read_dir(plan.join("verify.1")).unwrap();
        let [shard] = &shards.map(|shard| shard.unwrap().path()).collect::<Vec<_>>()[..] else {
            panic!("one shard")
        };
        let shard = Shard::from_bytes(&fs::read(shard).unwrap()).unwrap();
        let tier = shard.by_outcome.unwrap();
        assert_eq!(tier.keys, 2, "{tag}");
        let mut want = [a, b].map(|name| {
            let name = format!("kit::{name}");
            if !cut {
                return (name, 1);
            }
            let digest = content_digest(name.as_bytes()).to_string();
            (format!("{} #{}", &name[..4078], &digest[..16]), 1)
        });
        want.sort();
        let rows: Vec<_> = tier.templates.into_iter().map(|t| (t.name, t.keys)).collect();
        assert_eq!(rows, want, "{tag}");
    }
}
