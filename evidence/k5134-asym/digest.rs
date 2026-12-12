use slip_digest::{Detail, Input, Options, ReadOnly};
use slip_kiln::snippet::{Snippet, parse};
use slip_model::keys::RuleTable;

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let src = std::fs::read_to_string(path).unwrap();
    std::thread::Builder::new()
        .stack_size(256 * 1024 * 1024)
        .spawn(move || {
            for define in ["", "#define QUALIFIED\n"] {
                let src = format!("{define}{src}");
                println!("image {define:?}");
                let snippet = Snippet {
                    files: &[("probe.cpp", &src)],
                    main: "probe.cpp",
                    include: &[],
                    std: "c++20",
                };
                parse(&snippet, |parsed| {
                    assert_eq!(parsed.errors, 0, "{}", parsed.diagnostics);
                    let input = Input {
                        ast: parsed.ast,
                        sm: parsed.sm,
                        subject_path: &|id| parsed.path(id).unwrap_or_default().as_bytes().to_vec(),
                        inclusions: Some(parsed.inclusions()),
                    };
                    let options = Options {
                        rules: &RuleTable::empty(),
                        read_only: ReadOnly::NO_FILE,
                        existing: &[],
                        existing_local: &[],
                        existing_openings: &[],
                        detail: Detail::All,
                        names: true,
                        rule_use: false,
                        reach_net: false,
                        owned_lists: false,
                    };
                    let report = slip_digest::reach::audit(&input, &options);
                    let output = &report.output;
                    for unit in output
                        .digests
                        .groups
                        .iter()
                        .flat_map(|group| group.units.as_deref().unwrap_or(&[]))
                    {
                        let name = output
                            .names
                            .iter()
                            .find(|(key, _)| *key == unit.key)
                            .map(|(_, name)| name.as_str());
                        println!("{:?} {} {}", name, unit.key, unit.digest);
                    }
                    for node in report.unaccounted() {
                        println!("unaccounted: {}", node.describe());
                    }
                })
                .unwrap();
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
