// What clang 19 accepts on a namespace-definition, and what it does with it.
namespace [[gnu::visibility("hidden")]] g1 { void f() {} }              // = visibility
namespace [[gnu::abi_tag("x")]] g2 { }                                  // non-inline: ignored (warning)
namespace [[gnu::deprecated]] g3 { }                                    // = deprecated
namespace [[maybe_unused]] g4 { }                                       // warning: ignored
namespace [[nodiscard]] g5 { }                                          // warning: ignored
namespace [[vendor::thing]] g6 { }                                      // warning: unknown, ignored
namespace g7 __attribute__((unknown_thing)) { }                         // warning: unknown, ignored
namespace g8 __attribute__((unused)) { }                                // warning: ignored
namespace g9 __attribute__((annotate("x"))) { void f() {} }             // accepted, kept on the opening
namespace g10 __attribute__((unavailable)) { int x; }                   // accepted
namespace g11 __attribute__((availability(macos, introduced=10.1))) { } // accepted
namespace g12 __attribute__((weak)) { }                                 // warning: ignored
namespace g13 __attribute__((used)) { }                                 // warning: ignored
namespace [[clang::annotate("y")]] g15 { }
namespace [[deprecated]] { int anon; }                                  // warning: ignored on anonymous
namespace g16 __attribute__((internal_linkage)) { void f(){} }
namespace g17 __attribute__((warn_unused)) {}
namespace g18 __attribute__((no_instrument_function)) { void f(){} }
namespace g20 __attribute__((nodebug)) { void f(){} }
namespace g21 __attribute__((exclude_from_explicit_instantiation)) { }
namespace g22 __attribute__((__type_visibility__("default"))) { }
