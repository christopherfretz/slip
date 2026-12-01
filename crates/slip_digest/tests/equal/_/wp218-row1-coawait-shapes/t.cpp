#include "side.h"
// std: c++20
// WP-218 review (probe landed in fix round 1) (Q7, ledger row 1): pattern
// co_await / co_yield shapes with an operand that cannot overload. Kiln
// WP-3805 records their `operator co_await` set, so the pair is equal; the
// gate `coawait_set_or_refuse` (`kiln/coawait-no-oper-set`) never fired on
// them and was removed with row 1 in fix round 1.

namespace std {
template <class R, class... A> struct coroutine_traits { using promise_type = typename R::promise_type; };
template <class P = void> struct coroutine_handle {
  static coroutine_handle from_address(void *) noexcept; void *address() const noexcept;
  template <class Q> coroutine_handle(coroutine_handle<Q>) noexcept; coroutine_handle() noexcept;
};
template <> struct coroutine_handle<void> {
  static coroutine_handle from_address(void *) noexcept; void *address() const noexcept;
  coroutine_handle() noexcept; template <class Q> coroutine_handle(coroutine_handle<Q>) noexcept;
};
}
struct Never { bool await_ready() noexcept; void await_suspend(std::coroutine_handle<>) noexcept; void await_resume() noexcept; };
struct Aw { bool await_ready() noexcept; void await_suspend(std::coroutine_handle<>) noexcept; int await_resume() noexcept; };
struct Aw2 { bool await_ready() noexcept; void await_suspend(std::coroutine_handle<>) noexcept; int await_resume() noexcept; };
struct Aw3 { bool await_ready() noexcept; void await_suspend(std::coroutine_handle<>) noexcept; int await_resume() noexcept; };
Aw2 operator co_await(const Aw&);
template <class T> struct Task { struct promise_type {
  Task get_return_object(); Never initial_suspend() noexcept; Never final_suspend() noexcept;
  void return_void(); void unhandled_exception();
  Aw await_transform(int*); Aw await_transform(Aw); Aw yield_value(int);
}; };
struct NTask { struct promise_type {
  NTask get_return_object(); Never initial_suspend() noexcept; Never final_suspend() noexcept;
  void return_void(); void unhandled_exception();
  template <class U> Aw await_transform(U*); template <class U> Aw yield_value(U);
}; };

enum E { e0 };
namespace lib {
template <class T> Task<T> a1(T *p) { int r = co_await p; (void)r; }
template <class T> Task<T> a2(T) { int r = co_yield 0; (void)r; }
template <class T> NTask a3(T *p) { int r = co_await p; (void)r; }
template <class T> NTask a4(T *t) { int r = co_yield t; (void)r; }
template <class T> struct K { Task<T> m(int *p) { int r = co_await p; (void)r; } Task<T> y() { int r = co_yield 1; (void)r; } };
template <class T> Task<T> a5(T **pp) { int r = co_await *pp; (void)r; }
template <class T> Task<T> a6(T) { int r = co_yield (0, 1); (void)r; }
template <class T> NTask a7(T) { int r = co_await (int *)nullptr; (void)r; }
template <class T> Task<T> a8(T) { auto l = [](int *p) -> Task<T> { int r = co_await p; (void)r; }; (void)l; int r = co_yield sizeof(T); (void)r; }
template <class T> NTask a9(T) { int r = co_yield e0; (void)r; }
inline auto gl = [](auto *p) -> NTask { int r = co_await p; (void)r; };
}
void use() { int x = 0; int *px = &x; lib::a1(&x); lib::a2(0); lib::a3(&x); lib::a4(&x); lib::K<int>{}.m(&x); lib::K<int>{}.y(); lib::a5(&px); lib::a6(0); lib::a7(0); lib::a8(0); lib::a9(0); lib::gl(&x); }
