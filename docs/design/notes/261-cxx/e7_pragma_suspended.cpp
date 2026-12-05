// A namespace opening with a visibility attribute suspends `#pragma GCC visibility` in its body:
// the members take the opening's visibility, not the pragma's.
#pragma GCC visibility push(hidden)
namespace a { void f() {} }                                            // hidden (pragma)
namespace b __attribute__((visibility("default"))) { void f() {} }     // default (the opening)
namespace c __attribute__((visibility("default"))) { namespace in { void f() {} } } // default
#pragma GCC visibility pop
