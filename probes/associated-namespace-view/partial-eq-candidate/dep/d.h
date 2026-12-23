namespace acme { struct Q { }; int hit(Q); bool operator==(Q, Q); }
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(T() == T())>::type> { static constexpr int v = 9; };
