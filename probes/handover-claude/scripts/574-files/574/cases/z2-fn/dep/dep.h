#pragma once
namespace legacy {
struct B { static constexpr int k() { return 4; } };
struct S : B {};
namespace detail { inline constexpr int inner = 4; }
namespace n1 { struct E { char c[1]; }; }
}
#define DEPK() B::k()
#define DEPS() S
namespace legacy { template <class T> int call(const T &t) { return hook(t); } }
