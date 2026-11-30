#include "side.h"
// WP-106 FR2 adversarial sweep (Axis 3: templates, instantiations, CTAD, co_await):
// Partial specialization of variable template, alias template, nested class
// template, member template, explicit instantiation, CTAD, and DependentCoawaitExpr.
namespace std {
template <class = void> struct coroutine_handle {
    static coroutine_handle from_address(void *);
    void *address() const;
};
template <class R, class...> struct coroutine_traits {
    struct promise_type {
        struct Await {
            bool await_ready() noexcept;
            template <class P> void await_suspend(P) noexcept;
            int await_resume() noexcept;
        };
        R get_return_object();
        Await initial_suspend();
        Await final_suspend() noexcept;
        void return_void();
        void unhandled_exception();
    };
};
}
struct Task {};
struct Awaiter {
    template <class P> Awaiter(P);
    bool await_ready() noexcept;
    template <class P> void await_suspend(P) noexcept;
    int await_resume() noexcept;
};

template <class T> using U = __typeof_unqual__(T);
template <class T> struct CtadBox { CtadBox(T); };
template <class T> constexpr int vt = 0;
template <class T> constexpr int vt<U<T> *> = 1;

template <class T> struct Outer {
    template <class V> struct Inner {
        __typeof_unqual__(_Atomic(V)) *p;
        template <class W> int mf(_BitInt(8 + __is_same(U<W>, int))) { return 0; }
        template <class W> void ctad_fn(W w) { CtadBox x(w); (void)x; }
    };
    int plain;
};
template struct Outer<int>;

template <class T> Task coro_dep(T t) {
    int k = co_await Awaiter(static_cast<__typeof_unqual__(_Atomic(T)) *>(0));
    (void)k;
    (void)t;
    co_return;
}
Task coro_nondep() {
    int k = co_await Awaiter(static_cast<__typeof_unqual__(_Atomic int) *>(0));
    (void)k;
    co_return;
}
