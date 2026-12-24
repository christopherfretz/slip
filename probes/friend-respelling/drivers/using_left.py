"""Alternatives: a using-declaration left in the stayer's namespace, which argument-dependent lookup finds."""
import values
from values import S, fd, tt, od, cv, mo, g, B0
C = {}
g3 = "template <class T> int f(const T&) { return 1; }\n"
mf = "int main() { legacy::S s; return %s; }\n"
def add(name, base, h, main, extra):
    c = dict(values.C[base]); p = (h, '#include "s.h"\n' + main, B0)
    c["posts"] = {"a using-declaration left in legacy (right)": p}; c["extra"] = extra; C[name] = c
fh = lambda top: top + "namespace acme { int f(const ::legacy::S&); }\n" + S("friend int (::acme::f)(const S&);") + "namespace legacy { using ::acme::f; }\nnamespace acme { " + fd % "const ::legacy::S&" + " }\n"
oh = "namespace acme { bool operator==(const ::legacy::S&, const ::legacy::S&); }\n" + S("friend bool (::acme::operator==)(const S&, const S&);", cv) + "namespace legacy { using ::acme::operator==; }\nnamespace acme { " + od % ("::legacy::S", "::legacy::S") + " }\n"
K = "3 a call that found the friend through its argument"
for tag, ex in (("", {}), (" + placed", 1)):
    pf = "placed [using_declaration] legacy::f\n" if ex else ""
    po = "placed [using_declaration] legacy::operator==\n" if ex else ""
    add("X3" + tag, K, fh(g3), mf % "f(s)", pf)
    add("X3b" + tag, "3b the call is in a template", fh(tt), mf % "lib::call(s)", pf)
    add("X3c" + tag, "3c an operator of a class that converts to int", oh, mo % "a == b", po)
