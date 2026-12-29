#pragma once
namespace legacy { namespace vend {          // a read-only vendor library that declares into the from-namespace
struct Code { constexpr Code() : v(0) {} constexpr explicit Code(int x) : v(x) {} int v; };
static_assert(([]() constexpr { constexpr Code a[] = {Code(), Code(3)}; (void)a; return true; })(), "constexpr check");
template <class T> struct Box { T t; };
} }
