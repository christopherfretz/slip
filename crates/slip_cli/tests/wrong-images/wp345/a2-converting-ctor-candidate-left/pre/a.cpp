namespace kit {
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <class T> T &&declval();
template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
}
namespace lib2 {
template <class F> struct function_ref;
template <class R> struct function_ref<R()> {
  R (*cb)() = nullptr;
  template <class C>
  function_ref(C &&, kit::enable_if_t<sizeof(decltype(kit::declval<C>()())) == sizeof(R)> * = nullptr) {}
  function_ref(R (*f)()) : cb(f) {}
};
inline int begin(function_ref<int()> f) { return f.cb(); }
}
struct Meta { int a, b; };
namespace outer {
inline int begin(lib2::function_ref<Meta()>) { return 50; }
namespace legacy {
inline int seven() { return 7; }
int use() { lib2::function_ref<int()> d(&seven); return begin(d); }
}
}
int main() { return outer::legacy::use(); }
