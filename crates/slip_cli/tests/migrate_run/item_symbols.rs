//! WP-968, `spec/landed/migrate/WP-968.md`: the item of a reader that the comparison of the
//! compiled code refuses says how many symbols differ and names the first of them.
use super::conflict_list::{items, what};
use super::emitted_images::{Compiler, clang, compiled_by, gccs};
use super::wp438_judge::run_to_end;
use super::wp463_ladders::rows;
use super::*;

/// Reduced from real code: a class whose `members` return their own names, and with
/// `with_f` a function that does. `main` calls them all and does not change.
fn program(members: &[&str], with_f: bool) -> String {
    let own = "const { return __PRETTY_FUNCTION__; }\n";
    let class: Vec<_> = members.iter().map(|m| format!("  const char *{m}() {own}")).collect();
    let calls: Vec<_> = members.iter().map(|m| format!("std::puts(k.{m}()); ")).collect();
    let [class, calls] = [class.concat(), calls.concat()];
    let [f, call] = if with_f {
        ["const char *f() { return __PRETTY_FUNCTION__; }\n", "std::puts(legacy::f()); "]
    } else {
        [""; 2]
    };
    format!(
        "#include <cstdio>\nnamespace legacy {{\nstruct K {{\n{class}}};\n{f}}}\n\
         int main() {{ legacy::K k; {calls}{call}}}\n"
    )
}

/// The one item of a run that `compiler` ends, and the text of the list.
fn item(tag: &str, main: &str, compiler: &Compiler) -> (Value, String) {
    let root = test_root(&format!("wp968-{tag}-{}", compiler.name));
    let rounds = root.join("rounds");
    let options = ["--judged-control", "--closed-world", "--rounds-dir", rounds.to_str().unwrap()];
    let path = compiler.path.display().to_string();
    let parse = (&options[..], "gnu++23");
    let (code, said, _) = run_to_end(&root, "", main, "", &[], parse, |db| compiled_by(db, &path));
    assert_eq!(code, 1, "{}: {said}", compiler.name);
    let list = json::parse(&fs::read(rounds.join("conflicts.json")).unwrap()).unwrap();
    let [item] = items(&list) else { panic!("{list:?}") };
    assert_eq!(what(item), ["proof", "compiled", "gap", "refused"], "{item:?}");
    let text = fs::read_to_string(rounds.join("conflicts.txt")).unwrap();
    (item.clone(), text)
}

fn compilers(what: &str) -> Vec<Compiler> {
    [clang()].into_iter().chain(gccs(what)).collect()
}

const FIVE: [&str; 5] = ["a", "b", "c", "d", "e"];

/// The count and the names are of symbols. The class is one unit however many of its
/// members differ, and it is `near`.
#[test]
fn wp968_the_item_counts_the_symbols_and_not_their_units() {
    for compiler in compilers("the symbols of an item") {
        let [f, a, b, c] =
            ["_ZN6legacy1fEv", "_ZNK6legacy1K1aEv", "_ZNK6legacy1K1bEv", "_ZNK6legacy1K1cEv"];
        for (tag, with_f, n, names) in [("six", true, 6, [f, a, b]), ("five", false, 5, [a, b, c])]
        {
            let (item, text) = item(tag, &program(&FIVE, with_f), &compiler);
            let message = get_str(&item, "message").unwrap();
            let [first, second, third] = names;
            let end = format!(
                ", first at `{first}`; {n} symbols differ: `{first}`, `{second}`, `{third}`, ..."
            );
            assert!(message.ends_with(&end), "{}: {message}", compiler.name);
            assert_eq!(get_u64(&item, "symbols_differing"), Some(n), "{item:?}");
            assert!(text.contains(&end), "{text}");
            let near = rows(&item, "entities").iter();
            let near = near.filter(|entity| get_str(entity, "role") == Some("near"));
            let near: Vec<_> = near.filter_map(|entity| get_str(entity, "name")).collect();
            assert!(near.contains(&"legacy::K"), "{item:?}");
        }
    }
}

/// `f` differs by its code, for it takes the length of its name, and the five members
/// only by a text. All are counted, by their names in the image.
#[test]
fn wp968_a_symbol_that_differs_by_a_text_counts_beside_one_that_differs_by_code() {
    let main = program(&FIVE, true)
        .replace("const char *f() { return ", "unsigned long f() { return __builtin_strlen(")
        .replace("__; }\n}\nint main", "__); }\n}\nint main")
        .replace("std::puts(legacy::f())", "std::printf(\"%lu\\n\", legacy::f())");
    for compiler in compilers("the symbols of a mixed item") {
        let (item, _) = item("mixed", &main, &compiler);
        let message = get_str(&item, "message").unwrap();
        let end = ", first at `_ZN4acme1fEv`; 6 symbols differ: `_ZN4acme1fEv`, \
                   `_ZNK4acme1K1aEv`, `_ZNK4acme1K1bEv`, ...";
        assert!(message.ends_with(end), "{}: {message}", compiler.name);
        assert_eq!(get_u64(&item, "symbols_differing"), Some(6), "{item:?}");
    }
}

/// One symbol is the one at `first at`, and has no list.
#[test]
fn wp968_one_symbol_is_the_first_and_no_list() {
    for compiler in compilers("the one symbol of an item") {
        let (item, _) = item("one", &program(&[], true), &compiler);
        let message = get_str(&item, "message").unwrap();
        assert!(message.ends_with(", first at `_ZN6legacy1fEv`"), "{}: {message}", compiler.name);
        assert_eq!(get_u64(&item, "symbols_differing"), Some(1), "{item:?}");
    }
}
