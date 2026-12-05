template <class...> using void_t = void;
namespace n { struct S {
#ifndef B
  struct X { char a[1]; };
  struct Y { char a[2]; };
#else
  struct Y { char a[1]; };
  struct X { char a[2]; };
#endif
}; }
template <class T, class = void> struct PP { static constexpr int v = 0; };
template <class T> struct PP<T, void_t<typename T::X, typename T::Y>> { static constexpr int v = 1;
#ifdef PROOF
 static_assert(sizeof(typename T::X) == 1, "binds the other member");
#endif
};
static_assert(PP<n::S>::v == 1, "the partial is selected");
