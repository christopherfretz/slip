"""mkprobes.py <outdir>: write hunt probes as <name>/{pre,post}/m.cpp + flags (NS/@/% as in the review tests)."""
import sys, pathlib
AA = "--target=aarch64-linux-android30"
XL = "--target=x86_64-unknown-linux-gnu"
UNAV = "__attribute__((availability(android, unavailable)))"
CUNAV = "[[clang::availability(android, unavailable)]]"
NESTED_OOL = "namespace NS { template<class T> struct O { template<class U> struct I { int a(); }; }; template<class T> template<class U> @ int O<T>::I<U>::a() { return 1; } }\nint u() { return NS::O<int>::I<int>().a(); }\n"
NESTED_IN = "namespace NS { template<class T> struct O { template<class U> struct I { @ int a() { return 1; } }; }; }\nint u() { return NS::O<int>::I<int>().a(); }\n"
FN = "namespace NS { @ int a() { return 1; } }\nint u() { return NS::a(); }\n"
P = [
 ("h01-cxxclang-nested-ool-unav", NESTED_OOL, CUNAV, AA),
 ("h02-nested-ool-sfut", NESTED_OOL, "__attribute__((availability(android, strict, introduced=31)))", AA),
 ("h03-nested-ool-obs", NESTED_OOL, "__attribute__((availability(android, introduced=21, obsoleted=29)))", AA),
 ("h04-nested-ool-unav-linux-ctl", NESTED_OOL, UNAV, XL),
 ("h05-nested-ool-ios-ctl", NESTED_OOL, "__attribute__((availability(ios, unavailable)))", AA),
 ("h06-fn-unav-message", FN, "__attribute__((availability(android, unavailable, message=\"gone\")))", AA),
 ("h07-fn-obs-replacement", FN, "__attribute__((availability(android, introduced=21, obsoleted=29, replacement=\"b\")))", AA),
 ("h08-fn-deprecated-replacement-ctl", FN, "__attribute__((deprecated(\"old\", \"b\")))", AA),
 ("h09-fn-plain-unavailable", FN, "__attribute__((unavailable))", XL),
 ("h10-fn-plain-unavailable-msg", FN, "__attribute__((unavailable(\"gone\")))", XL),
 ("h11-cxxgnu-error-nested-ool", NESTED_OOL, "[[gnu::error(\"boom\")]]", XL),
 ("h12-cxxgnu-error-nested-inclass-called", NESTED_IN, "[[gnu::error(\"boom\")]]", XL),
 ("h13-cxxgnu-warning-nested-ool", NESTED_OOL, "[[gnu::warning(\"boom\")]]", XL),
 ("h14-gnu-error-nested-ool", NESTED_OOL, "__attribute__((error(\"boom\")))", XL),
 ("h15-fn-diagnose-if-error", FN, "__attribute__((diagnose_if(1, \"boom\", \"error\")))", XL),
 ("h16-typedef-unav", "namespace NS { typedef int T @; }\nint u() { NS::T t = 1; return t; }\n", UNAV, AA),
 ("h17-conversion-unav", "namespace NS { struct X { @ operator int() { return 1; } }; }\nint u() { return NS::X(); }\n", UNAV, AA),
 ("h18-operator-unav", "namespace NS { struct X {}; @ int operator+(X, X) { return 1; } }\nint u() { return NS::X() + NS::X(); }\n", UNAV, AA),
 ("h19-scoped-enumerator-unav", "namespace NS { enum class E { A @ = 1 }; }\nint u() { return (int)NS::E::A; }\n", UNAV, AA),
 ("h20-ctor-unav", "namespace NS { struct X { @ X() {} int a() { return 1; } }; }\nint u() { return NS::X().a(); }\n", UNAV, AA),
 ("h21-ctor-error-called", "namespace NS { struct X { @ X() {} int a() { return 1; } }; }\nint u() { return NS::X().a(); }\n", "__attribute__((error(\"boom\")))", XL),
 ("h22-cxxclang-nested-ool-obs", NESTED_OOL, "[[clang::availability(android, introduced=21, obsoleted=29)]]", AA),
 ("h23-partial-spec-member-ool-unav", "namespace NS { template<class T> struct X; template<class T> struct X<T*> { int a(); }; template<class T> @ int X<T*>::a() { return 1; } }\nint u() { return NS::X<int*>().a(); }\n", UNAV, AA),
 ("h24-ctsm-fn-ool-unav", "namespace NS { template<class T> struct X { static int a(); }; template<class T> @ int X<T>::a() { return 1; } }\nint u() { return NS::X<int>::a(); }\n", UNAV, AA),
 ("h25-nested-ool-error-called-c", "namespace NS { template<class T> struct O { template<class U> struct I { @ int a(); }; }; template<class T> template<class U> int O<T>::I<U>::a() { return 1; } }\nint u() { return NS::O<int>::I<int>().a(); }\n", "__attribute__((error(\"boom\")))", XL),
 ("h26-alias-template-unav", "namespace NS { template<class T> using A @ = T; }\nint u() { NS::A<int> t = 1; return t; }\n", UNAV, AA),
]
out = pathlib.Path(sys.argv[1])
for name, text, attr, flags in P:
    d = out / name
    for ph, ns, a in (("pre", "legacy", ""), ("post", "acme", attr)):
        (d / ph).mkdir(parents=True, exist_ok=True)
        (d / ph / "m.cpp").write_text(text.replace("NS", ns).replace("@", a))
    (d / "flags").write_text(flags + "\n")
print(len(P))
