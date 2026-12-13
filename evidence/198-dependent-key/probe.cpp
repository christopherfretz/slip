namespace llvm {
template <class T> T &&forward(T &value) {
  return static_cast<T &&>(value);
}

template <class T, class F> auto map_range(T &&value, F f) {
  return f(value);
}

template <class T> auto make_second_range(T &&value) {
  return llvm::map_range(llvm::forward<T>(value),
                         [](auto elt) -> decltype((elt.second)) {
                           return elt.second;
                         });
}
}

struct Pair { int first; int second; };
int use(Pair &pair) { return llvm::make_second_range(pair); }
