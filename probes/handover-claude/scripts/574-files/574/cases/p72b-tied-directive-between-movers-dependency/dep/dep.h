#pragma once
namespace legacy {
struct B { static constexpr int k() { return 4; } };
struct S : B {};
namespace detail { inline constexpr int inner = 4; }
template <int N> struct DQ { static constexpr int v = N; };
}
#define DEPK() B::k()
#define DEPNS() detail
#define DEPS() S
namespace legacy { namespace n1 { struct E { char c[1]; }; } }
