//! One clean constructor and two failing variants per case, shared by
//! the map tests of the recovered AST and the verification tests of both images.

pub struct Case(pub &'static str, &'static str, [&'static str; 3]);

impl Case {
    pub fn sources(&self) -> [String; 3] {
        assert!(self.1.contains('@'), "{}", self.0);
        self.2.map(|value| self.1.replace('@', value))
    }
}

const VALUES: [&str; 3] = ["2", "nullptr", "\"bad\""];

pub const MISSING: Case =
    Case("missing", "struct C { int x,y; C() : x(1), @(2) {} };", ["y", "absent", "missing"]);
pub const BASE: Case =
    Case("base", "struct B { B(int); }; struct C:B { int x; C() : B(@), x(1) {} };", VALUES);
pub const MEMBER: Case =
    Case("member", "struct M { M(int); }; struct C { int x; M m; C() : x(1), m(@) {} };", VALUES);
pub const DUPLICATE: Case =
    Case("duplicate", "struct C { int x,y; C() : x(1), @ {} };", ["y(2)", "x(2)", "x(3)"]);
pub const IMPLICIT: Case = Case(
    "implicit",
    "struct D { D(); }; struct C { D d; int x,y; C() : x(1), @(2) {} };",
    ["y", "absent", "missing"],
);
pub const DELEGATION: Case = Case("delegation", "struct C { C(int); C() : C(@) {} };", VALUES);
pub const TEMPLATE: Case = Case(
    "template",
    "template<class T> struct C { int x; T y; C() : x(1), y(@) {} }; C<int> c;",
    VALUES,
);
pub const DMI: Case =
    Case("dmi", "template<class T> struct C { int x; T y = @; C() : x(1) {} }; C<int> c;", VALUES);
