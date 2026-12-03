// `#pragma clang attribute` can put abi_tag on every namespace opening in its range.
struct __attribute__((abi_tag("T1"))) X {};
#pragma clang attribute push(__attribute__((abi_tag("T1"))), apply_to = namespace)
namespace a { inline namespace v1 { X f() { return {}; } } }   // first opening tagged by the pragma: no B2T1
#pragma clang attribute pop
namespace b { inline namespace v1 { X f() { return {}; } } }   // B2T1
