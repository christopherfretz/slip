template <class T> constexpr bool ok = true; template <class... T> struct P { P() requires (ok<T> && ...) { } }; auto p = P{};
