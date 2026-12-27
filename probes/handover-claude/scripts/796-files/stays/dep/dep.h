#pragma once
namespace newer { struct Dep { int n; }; }
namespace gen { template <class X> int hash_value(const X &) { return 0; } template <class X> int get(const X &x) { return hash_value(x); } }
namespace gen { template <int N> struct Num { static constexpr int one = N > 0; }; template <class X> int named(const X &) { return Num<(int)sizeof(__PRETTY_FUNCTION__)>::one; } }
