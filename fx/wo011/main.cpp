
namespace std {
template <class R, class...> struct coroutine_traits { using promise_type = typename R::promise_type; };
template <class P = void> struct coroutine_handle {
    static coroutine_handle from_address(void*) noexcept { return {}; }
    void* address() const noexcept { return nullptr; }
    operator coroutine_handle<void>() const noexcept { return {}; }
};
struct suspend_never {
    bool await_ready() const noexcept { return true; }
    void await_suspend(coroutine_handle<>) const noexcept {}
    void await_resume() const noexcept {}
};
}
namespace cor {
struct Awaiter {
    bool await_ready() const noexcept { return true; }
    void await_suspend(std::coroutine_handle<>) const noexcept {}
    int await_resume() const noexcept { return 7; }
};
struct Awaitable {};
Awaiter operator co_await(Awaitable) { return {}; }
struct Task {
    struct promise_type {
        Task get_return_object() { return {}; }
        std::suspend_never initial_suspend() { return {}; }
        std::suspend_never final_suspend() noexcept { return {}; }
        void return_void() {}
        void unhandled_exception() {}
    };
};
}
cor::Task f(cor::Awaitable a, cor::Awaiter direct) {
    (void) co_await a;
    (void) co_await direct;
}
