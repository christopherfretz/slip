// Each line is an error in clang 19.
namespace g14 __attribute__((section("s"))) { }                         // warning: ignored
namespace g19 __attribute__((visibility("hidden"), visibility("default"))) { void f(){} }
namespace __declspec(deprecated) d1 { }   // -fdeclspec: not in the grammar of a namespace-definition
namespace d2 __declspec(dllexport) { }    // the same
