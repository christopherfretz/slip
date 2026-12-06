namespace legacy {
template<class...> using Void = void;
struct First {};
struct Second {};
struct A { using first = First; };
struct B { using first = Second; };
struct X : A { using last = long; };
template<class T, class, class> struct Select { static constexpr bool value = false; };
template<class T> struct Select<T, Void<typename T::first::missing>, Void<typename T::last>> {
  static constexpr bool value = true;
};
bool use() { return Select<X, void, void>::value; }
}
