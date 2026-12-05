template<class...> using void_t = void;
struct Base { constexpr operator int() const { return 0; } };
namespace n { struct S : Base {
#ifndef B
  constexpr operator int() const { return 0; }
#endif
}; }
template<class T, class = void> struct P { static constexpr int v = 0; };
template<class T> struct P<T, void_t<char[1 + int(T())]>> {
    static constexpr int v = 1;
#ifdef PROOF
    static_assert(!__is_same(decltype(&T::operator int), int (Base::*)() const), "binds Base::operator int");
#endif
};
static_assert(P<n::S>::v == 1);
