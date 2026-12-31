#pragma once
namespace legacy {
    struct B { static constexpr int k() { return 4; } };
    struct S : B {};
    struct P { int a, b; };
    namespace in { inline int q() { return 6; } }
    template <class T> int f(T &, int) { return 1; }
    template <class T> int do_f(T &, int) { return 1; }
}
#define DEPK() B::k()
#define USE_Q using in::q
