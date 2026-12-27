template <class... T> struct P { P() requires (sizeof...(T) == 0) { } }; auto p = P{};
