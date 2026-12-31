//! WP-1053 (`docs/wp/WP-1053.md`): a class that is completed below its first use through
//! `std::unique_ptr`. The body of `std::default_delete<T>::operator()` is `constexpr` in
//! C++23 and asks for `sizeof(T)`. The front end made the body at the use and refused the
//! unit before Kiln's WP-6967. GCC accepts it.
use super::emitted_images::gccs;
use super::plan_gaps::run_after;
use super::unplanned_reader::apply;
use super::*;

const STANDARD: &str = "gnu++23";

/// Two owners and their uses of a class before it is complete, one of the namespace and
/// one of the owner, from the front end's
/// `tests/conformance/temp.point/Inputs/constexpr-incomplete-owner.cpp`. The program
/// returns 0 when the destructors that stand below have run for all four objects.
const SOURCE: &str = "#include <memory>
namespace legacy {
struct Item;
struct Holder { std::unique_ptr<Item> p; Holder(); ~Holder(); void clear(); };
Holder::Holder() = default;
Holder::~Holder() = default;
void Holder::clear() { p.reset(); }
struct Owner { struct Impl; std::unique_ptr<Impl> p; Owner(); ~Owner(); void clear(); };
Owner::Owner() = default;
Owner::~Owner() = default;
void Owner::clear() { p.reset(); }
struct Item { int *gone; ~Item() { ++*gone; } };
struct Owner::Impl { int *gone; ~Impl() { *gone += 10; } };
}
template <class O, class T> void use(int &gone) {
  O o;
  o.p.reset(new T{&gone});
  o.clear();
  o.p.reset(new T{&gone});
}
int main() {
  int gone = 0;
  use<legacy::Holder, legacy::Item>(gone);
  use<legacy::Owner, legacy::Owner::Impl>(gone);
  return gone == 22 ? 0 : 1;
}
";

/// The unit parses with the library of GCC 13, or of GCC 14 where 13 is not installed.
/// Everything in the namespace moves, and the program has its value before and after with
/// that GCC. Clang refuses the sources, so it is not asked.
#[test]
fn wp1053_a_class_completed_below_its_unique_ptr_moves() {
    let gccs = gccs("a class completed below its first use through std::unique_ptr");
    let Some(gcc) = gccs.first() else { return };
    let mut asked = proc::program(&gcc.path);
    let library = asked.arg("-print-libgcc-file-name").output().unwrap();
    let library = String::from_utf8(library.stdout).unwrap();
    let library = Path::new(library.trim()).parent().unwrap().display().to_string();
    let digest = ["--outcome-digest", "only"];
    let ran = run_after("wp1053", STANDARD, "", &[("m.cpp", SOURCE)], &digest, |db| {
        let own = format!("[\"{}\"", oracle::oracle().as_command_word().display());
        let by = format!("[\"{}\", \"--gcc-install-dir={library}\"", gcc.path.display());
        let commands = fs::read_to_string(db).unwrap();
        assert!(commands.contains(&own), "{commands}");
        fs::write(db, commands.replace(&own, &by)).unwrap();
    });
    assert_eq!((ran.code, ran.stop()), (0, "refusal_free"), "{}: {}", gcc.name, ran.said);
    let value = || {
        let built = ran.root.join("built");
        let mut compile = (gcc.build)();
        compile.arg(format!("-std={STANDARD}")).args(["-w", "-o"]).arg(&built);
        let out = compile.arg(ran.root.join("src/m.cpp")).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        proc::program(&built).status().unwrap().code()
    };
    assert_eq!(value(), Some(0));
    apply(&ran.root);
    assert_eq!(value(), Some(0));
    let image = fs::read_to_string(ran.root.join("src/m.cpp")).unwrap();
    assert_eq!(image, SOURCE.replace("legacy", "acme"));
}
