//! WP-487 inputs for the parameter-record and verification tests.

const READ: &str = r#"struct PM { operator int() const; };
namespace M {
  char fresh(long);
  template<class T> struct id { using type = int; };
  template<class T> typename id<T>::type f(T, int x = sizeof(fresh(T{})))
      __attribute__((enable_if(x == 1, ""))) { return 1; }
  inline int f(...) { return 2; }
}
int use() { return M::f(PM{}); }"#;

const DROPPED: &str = r#"struct PM { operator int() const; };
namespace M {
  char fresh(long);
  template<class T> struct S {
    int f(int a, int x = sizeof(fresh(T{}))) requires (sizeof(T) != 1)
      __attribute__((enable_if(true, ""))) { return 1; }
    int f(long) { return 2; }
  };
}
int use() { return M::S<PM>{}.f(0); }"#;

#[derive(Clone, Copy)]
pub enum Case {
    Read,
    Plain,
    Unread,
    False,
    Loses,
    Variadic,
    Dropped,
}

impl Case {
    // The instantiated function and the zero-based slot of x.
    pub fn slot(self) -> (&'static str, usize) {
        match self {
            Self::Loses => ("M::f<PM>(PM, long, int)", 2),
            Self::Variadic => ("M::f<PM>(PM, int, ...)", 1),
            Self::Dropped => ("M::S<PM>::f(int, int) requires (sizeof(T) != 1)", 1),
            _ => ("M::f<PM>(PM, int)", 1),
        }
    }

    pub fn images(self) -> [String; 2] {
        let source = match self {
            Self::Read => READ.to_owned(),
            Self::Plain => READ.replace("typename id<T>::type f", "int f"),
            Self::Unread => READ.replace("x == 1", "true"),
            Self::False => READ.replace("x == 1", "false"),
            // No perfect match. The short promotes to int and converts
            // to long, so the template is checked and loses.
            Self::Loses => READ
                .replace("x == 1", "true")
                .replace("inline int f(...)", "inline int f(PM, int)")
                .replace("f(T, int x", "f(T, long, int x")
                .replace("M::f(PM{})", "M::f(PM{}, (short)1)"),
            Self::Variadic => READ.replace("T{})))", "T{})), ...)"),
            Self::Dropped => DROPPED.to_owned(),
        };
        ["old", "fresh"]
            .map(|name| format!("extern \"C\" int {name}(int x) {{ return x; }}\n{source}\n"))
    }
}
