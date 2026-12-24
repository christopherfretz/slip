//! WP-738. A kept declarator-id with C language linkage has no spelling
//! obligation: P0 keeps it before Kiln is asked for the certificate that gave
//! one (WP-329). So the comparison alone answers for that name. Each image of
//! `wp738_programs/wrong-images.txt` is one that a run published, edited at or
//! beside the kept name. Verify reads it as published, then with the
//! obligation, and accepts the same images: those that mean what the sources
//! mean.
use super::wp329_retained_spelling::{paths, verify};
use super::wp622_c_linkage::gcc_tool;
use super::*;
use slip_model::overlay::Obligation;

const HEADER: &str = "#pragma once\nnamespace legacy {\nint outside() { return 0; }\nnamespace sys {\n\
                      int moving() { return 0; }\nvoid run();\nextern \"C\" int c_fn(int);\n\
                      extern \"C\" int c_v;\nint moving2() { return 0; }\n}\n}\n";

/// An image: its name, its answers and its edits.
type Edited<'a> = (&'a str, [&'a str; 4], Vec<(String, String)>);

/// `=== name entity call`, the text with the kept name, `--- ` and the other
/// file; then for each image `*** name: `, what its program returns with Clang
/// and with GCC (`none`: not built), how verify's observer ends, its findings;
/// and the edits, `- old` and `+ new`.
struct Program<'a> {
    name: &'a str,
    entity: &'a str,
    call: &'a str,
    kept: &'a str,
    other: &'a str,
    images: Vec<Edited<'a>>,
}

impl<'a> Program<'a> {
    fn parse(name: &str) -> Program<'static> {
        let table: &'static str = include_str!("wp738_programs/wrong-images.txt");
        let start = table.find(&format!("=== {name} ")).unwrap() + 4;
        let text = table[start..].split("=== ").next().unwrap();
        let mut parts = text.split("*** ");
        let (head, other) = parts.next().unwrap().split_once("--- ").unwrap();
        let (line, kept) = head.split_once('\n').unwrap();
        let mut words = line.splitn(3, ' ');
        let mut word = || words.next().unwrap();
        let (name, entity, call) = (word(), word(), word());
        let images = parts.map(Program::image).collect();
        Program { name, entity, call, kept, other, images }
    }

    fn image(text: &'a str) -> Edited<'a> {
        let (head, edits) = text.split_once('\n').unwrap();
        let (name, answers) = head.split_once(": ").unwrap();
        let mut answers = answers.splitn(4, ' ');
        let answers = std::array::from_fn(|_| answers.next().unwrap_or(""));
        let lines: Vec<_> = edits.lines().map(|l| l[2..].replace("\\n", "\n")).collect();
        (name, answers, lines.chunks(2).map(|e| (e[0].clone(), e[1].clone())).collect())
    }

    fn source(&self) -> String {
        format!(
            "#include \"lookup.h\"\nusing namespace legacy;\nvoid sys::run() {{}}\n/*1*/\n{}/*2*/\n\
             int main() {{ sys::run(); /*3*/ return {} + 0 * sizeof(sys::{}) + outside() + \
             sys::moving() + sys::moving2(); }}\n",
            self.kept,
            self.call,
            if self.entity == "c_v" { "c_v" } else { "c_fn(0)" },
        )
    }
}

/// The text of `m.cpp`, its kept name, and the file's obligations, which move
/// with an edit before them.
struct Image {
    text: String,
    site: (u64, u64),
    others: Vec<Obligation>,
}

impl Image {
    fn edit(&mut self, old: &str, new: &str) {
        let at = self.text.find(old).unwrap_or_else(|| panic!("{old}: {}", self.text));
        self.text.replace_range(at..at + old.len(), new);
        let moved = |(lo, hi): (u64, u64)| {
            let (first, last) = (lo as usize, hi as usize);
            if last <= at {
                (lo, hi)
            } else if first >= at + old.len() {
                let by = |p: u64| p + new.len() as u64 - old.len() as u64;
                (by(lo), by(hi))
            } else {
                // The edit rewrites the text around the name.
                let name = &old[first - at..last - at];
                let lo = (at + new.find(name).unwrap()) as u64;
                (lo, lo + name.len() as u64)
            }
        };
        self.site = moved(self.site);
        for o in &mut self.others {
            (o.lo, o.hi) = moved((o.lo, o.hi));
        }
    }
}

/// A run's published image, and a store in which verify reads others.
struct Published {
    root: case_scratch::Scratch,
    plan: String,
    overlay: Overlay,
    texts: Vec<String>,
    /// `m.cpp` in the overlay.
    main: usize,
}

impl Published {
    fn of(program: &Program<'_>, standard: &str) -> Published {
        let root = test_root(&format!("wp738-{}-{}", program.name, &standard[3..]));
        let declared = root.join("declared.decl");
        let summary = wp438_judge::run_with_standard(
            &root,
            "3",
            &program.source(),
            "stay legacy::sys::run\n",
            &[("lookup.h", HEADER), ("other.cpp", program.other)],
            &["--declared", declared.to_str().unwrap()],
            standard,
        );
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
        let (src, store) = (root.join("src"), root.join("verify-store"));
        let mut args = os(&["parse", "-j", "1"]);
        paths(
            &mut args,
            &[
                ("--db", &src.join("compile_commands.json")),
                ("--owned", &src),
                ("--readonly", &src.join("dep")),
                ("--store", &store),
            ],
        );
        let (code, out, err) = run_slip_env(&args, None);
        assert_eq!(code, 0, "{out}\n{err}");
        let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();
        let id = Digest::from_hex(get_str(&summary, "overlay").unwrap()).unwrap();
        wp343_publish_overlay(&root.join("store"), &store, &id);
        let store = Store::open(&store, Access::Shared).unwrap();
        let overlay = store.read_object(Object::Overlay, &id).unwrap().unwrap();
        let overlay = Overlay::from_bytes(&overlay).unwrap();
        let text = |f: &slip_model::overlay::OverlayFile| {
            String::from_utf8(store.read_blob(&f.post.content).unwrap().unwrap()).unwrap()
        };
        let texts = overlay.files.iter().map(text).collect();
        let main = overlay.files.iter().position(|f| f.path.ends_with(b"/m.cpp")).unwrap();
        drop(store);
        Published { root, plan, overlay, texts, main }
    }

    /// The obligation of the last `sys::entity` in `m.cpp`: a use.
    fn use_of(&self, entity: &str) -> Obligation {
        let lo = (self.texts[self.main].rfind(&format!("sys::{entity}")).unwrap() + 5) as u64;
        let at = |o: &&Obligation| (o.file, o.hi) == (self.main as u64, lo + entity.len() as u64);
        *self.overlay.spellings.iter().find(at).expect("the use has an obligation")
    }

    fn image(&self, entity: &str) -> Image {
        let text = self.texts[self.main].clone();
        let from = text.find("/*1*/").unwrap();
        let lo = (from + text[from..].find(entity).unwrap()) as u64;
        let others = self.overlay.spellings.iter().copied().filter(|o| o.file == self.main as u64);
        Image { site: (lo, lo + entity.len() as u64), others: others.collect(), text }
    }

    /// Verify's exit, how the observer of `m.cpp` ends and its findings.
    fn verify(&self, image: &Image, extra: Option<Obligation>) -> (i32, String, String) {
        let mut overlay = self.overlay.clone();
        let id = {
            let store = Store::open(&self.root.join("verify-store"), Access::Exclusive).unwrap();
            let file = &mut overlay.files[self.main];
            file.post.content = store.publish_blob(image.text.as_bytes()).unwrap();
            file.post.size = image.text.len() as u64;
            file.spans = vec![OverlaySpan {
                pre_lo: 0,
                pre_hi: file.pre.size,
                post_lo: 0,
                post_hi: file.post.size,
            }];
            overlay.spellings.retain(|o| o.file != self.main as u64);
            overlay.spellings.extend(image.others.iter().copied().chain(extra));
            overlay.spellings.sort();
            store.publish_object(Object::Overlay, &overlay.to_bytes()).unwrap()
        };
        let (code, report) = verify(&self.root, &self.plan, id);
        let observers = get_field(&report, "observers").unwrap();
        let ended = |state: &&&str| get_u64(observers, state).is_some_and(|n| n > 0);
        let states = ["mismatch", "not_parsed", "unverifiable", "failed", "verified"];
        let state = *states.iter().find(ended).unwrap();
        let groups = get_field(&report, "findings").and_then(|f| get_field(f, "groups"));
        let finding =
            |g: &Value| format!("{} {}", get_str(g, "kind").unwrap(), get_str(g, "name").unwrap());
        let findings: Vec<_> =
            groups.and_then(Value::as_array).unwrap().iter().map(finding).collect();
        (code, state.to_owned(), findings.join("; "))
    }

    /// What the program of `image` returns with Clang and with GCC.
    fn values(&self, image: &Image, standard: &str) -> [Option<String>; 2] {
        let dir = self.root.join("image");
        fs::create_dir_all(dir.join("dep")).unwrap();
        for f in ["lookup.h", "other.cpp", "dep/lookup.h"] {
            fs::copy(self.root.join("src").join(f), dir.join(f)).unwrap();
        }
        for (f, text) in self.overlay.files.iter().zip(&self.texts) {
            let path = Path::new(std::str::from_utf8(&f.path).unwrap());
            fs::write(dir.join(path.file_name().unwrap()), text).unwrap();
        }
        fs::write(dir.join("m.cpp"), &image.text).unwrap();
        let program = dir.join("program");
        let run = |mut build: std::process::Command| {
            build.current_dir(&dir).arg(format!("-std={standard}")).args(["-w", "-O2", "-I."]);
            let built = build.args(["m.cpp", "other.cpp", "-o"]).arg(&program).output().unwrap();
            if !built.status.success() {
                return "none".to_owned();
            }
            let status = proc::program(&program).status().unwrap();
            status.code().map_or("signal".to_owned(), |c| c.to_string())
        };
        let gcc = gcc_tool().map(|(gcc, _)| {
            let mut gcc = gcc.command();
            gcc.env("PATH", std::env::var_os("PATH").unwrap()).env("TMPDIR", &*self.root);
            run(gcc)
        });
        [Some(run(oracle::oracle().link())), gcc]
    }
}

fn check(name: &str) {
    let program = Program::parse(name);
    for standard in ["c++17", "c++23"] {
        let published = Published::of(&program, standard);
        let key = published.use_of(program.entity).key;
        let right = published.image(program.entity);
        let own = |o: &Obligation| (o.lo, o.hi) == right.site;
        assert!(!right.others.iter().any(own), "{name}: the kept name has no obligation");
        let published_as = ("published", ["7", "7", "verified", ""], Vec::new());
        for (image, answers, edits) in std::iter::once(&published_as).chain(&program.images) {
            let tag = format!("{name} {image} {standard}");
            let mut wrong = published.image(program.entity);
            for (old, new) in edits {
                wrong.edit(old, new);
            }
            let (lo, hi) = wrong.site;
            assert_eq!(&wrong.text[lo as usize..hi as usize], program.entity, "{tag}");
            let [clang, gcc, state, findings] = *answers;
            let expected = (i32::from(state != "verified"), state.to_owned(), findings.to_owned());
            assert_eq!(published.verify(&wrong, None), expected, "{tag}: {}", wrong.text);
            let kept = Obligation { file: published.main as u64, lo, hi, key };
            assert_eq!(published.verify(&wrong, Some(kept)), expected, "{tag}: {}", wrong.text);
            for (got, want) in published.values(&wrong, standard).into_iter().zip([clang, gcc]) {
                assert!(got.is_none_or(|got| got == want), "{tag}, not {want}: {}", wrong.text);
            }
        }
    }
}

#[test]
fn wp738_images_of_a_kept_definition() {
    check("definition");
}

#[test]
fn wp738_images_of_a_kept_redeclaration() {
    check("redeclaration");
}

/// The call names the function without a qualifier.
#[test]
fn wp738_images_of_a_kept_redeclaration_that_a_call_finds() {
    check("bare");
}

#[test]
fn wp738_images_of_a_kept_default_argument() {
    check("default");
}

#[test]
fn wp738_images_of_a_kept_name_in_a_linkage_block() {
    check("block");
}

#[test]
fn wp738_images_of_a_kept_friend() {
    check("friend");
}

#[test]
fn wp738_images_of_a_kept_variable() {
    check("variable");
    check("variable-bare");
}

/// Only the name in the declaration is without an obligation. Each use that
/// the run respells has the one it had before; a use that keeps its text, the
/// call in `bare`, had none.
#[test]
fn wp738_a_use_keeps_its_obligation() {
    for (name, uses) in [("definition", 2), ("redeclaration", 2), ("bare", 1), ("friend", 2)] {
        let program = Program::parse(name);
        let published = Published::of(&program, "c++20");
        let key = published.use_of(program.entity).key;
        let image = published.image(program.entity);
        let main = image.text.find("int main()").unwrap() as u64;
        let of_entity: Vec<_> = image.others.iter().filter(|o| o.key == key).collect();
        assert_eq!(of_entity.len(), uses, "{name}: {}", image.text);
        assert!(of_entity.iter().all(|o| o.lo > main), "{name}: {}", image.text);
    }
}
