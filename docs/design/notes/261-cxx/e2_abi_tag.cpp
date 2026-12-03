// clang 19 never writes a namespace's abi_tag into a name. It reads the tags of the
// namespace's FIRST opening only, as "already used" tags: they suppress the implicit
// tag a function or variable takes from its return type / type.
struct __attribute__((abi_tag("T1"))) X {};
namespace a { inline namespace v1 __attribute__((abi_tag("T1"))) { X f() { return {}; } void p() {} } }
namespace a { inline namespace v1 { X g() { return {}; } } }                          // plain reopening: still suppressed
namespace b { inline namespace v1 { X f() { return {}; } } }
namespace b { inline namespace v1 __attribute__((abi_tag("T1"))) { X g() { return {}; } } } // tag only on a reopening: not read
namespace c __attribute__((abi_tag("T1"))) { X f() { return {}; } }                  // non-inline: ignored, warning
namespace d { inline namespace T1 __attribute__((abi_tag)) { X f() { return {}; } } } // no argument: the namespace's name
namespace e { inline namespace v1 __attribute__((abi_tag("T1"))) { X f() { return {}; } } }
namespace e { namespace v1 { X g() { return {}; } } }                                 // reopened plain
namespace f { inline namespace v1 __attribute__((abi_tag("T1"))) { namespace in { X f() { return {}; } struct Y { X m() { return {}; } }; X Y_use() { return Y().m(); } } } }
X none() { return {}; }
