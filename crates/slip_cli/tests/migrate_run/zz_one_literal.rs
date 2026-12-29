//! Probe: one literal of the program's own, not four, with a printed argument on the
//! other side of the choice. The first two tests ask for a refusal.

use super::*;

/// Runs `main` at `-O2` with `compiler` for both standards and both modes.
fn everywhere(tag: &str, main: &str, compiler: &Compiler, check: impl Fn(&str, &Ran)) {
    let program = Program { tag, dep: PRESENT, main };
    for standard in STANDARDS {
        for mode in LADDERS {
            check(standard, &program.run_with(compiler, standard, mode, &["-O2"]));
        }
    }
}

/// The literal stands where the length of the printed text is that of
/// `legacy::one()`.
const BY_LENGTH: &str = "const char *volatile last;
#define TEXT(x) pick(#x, (x))
static inline int pick(const char *t, int v) {
  last = __builtin_strlen(t) == 13 ? \"legacy::one()\" : t;
  return v;
}
namespace legacy { inline int one() { return 1; } }
int main() {
  int n = TEXT(legacy::one());
  return last[0] == 'l' ? 7 * n : 50 * n;
}
";

/// The literal stands where the call behind the printed argument has its old column.
/// The program does not read the printed text.
const BY_COLUMN: &str = "const char *volatile last;
#define SAID(x) say(#x, x)
#define TEXT(x) text(#x, (x))
static inline const char *text(const char *t, int) { return t; }
__attribute__((noinline)) static int say(const char *t, int v) { last = t; return v; }
namespace legacy { inline int one() { return 1; } }
static inline const char *pick(int c, const char *t) { return c == 44 ? \"legacy::one()\" : t; }
int main() {
  int n = SAID(legacy::one()); last = pick(__builtin_COLUMN(), TEXT(legacy::one()));
  return last[0] == 'l' ? 7 * n : 50 * n;
}
";

#[test]
fn zz_wp893_one_literal_chosen_by_the_length_of_the_printed_text_is_refused() {
    for compiler in compilers("one literal that follows a length") {
        everywhere("zz-one-length", BY_LENGTH, &compiler, |_, ran| refused(ran, &[CHANGED]));
    }
}

#[test]
fn zz_wp893_one_literal_chosen_by_a_column_is_refused() {
    everywhere("zz-one-column", BY_COLUMN, &clang(), |_, ran| refused(ran, &[CHANGED]));
}

/// The head publishes both, and the value changes. This one passes at the head.
#[test]
fn zz_wp893_one_literal_is_published_today() {
    for compiler in compilers("one literal that follows a length") {
        everywhere("zz-today-length", BY_LENGTH, &compiler, |standard, ran| {
            ran.published(&compiler, standard, [7, 50]);
        });
    }
    everywhere("zz-today-column", BY_COLUMN, &clang(), |standard, ran| {
        ran.published(&clang(), standard, [7, 50]);
    });
}

/// The control: the same choice by the column with no literal is refused.
#[test]
fn zz_wp893_a_column_without_a_literal_is_refused() {
    let main = BY_COLUMN
        .replace(
            "last = pick(__builtin_COLUMN(), TEXT(legacy::one()));",
            "int c = __builtin_COLUMN();",
        )
        .replace("return last[0] == 'l' ? 7 * n : 50 * n;", "return c == 40 ? 7 * n : 50 * n;");
    everywhere("zz-no-literal", &main, &clang(), |_, ran| refused(ran, &["became"]));
}
