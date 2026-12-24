template <class X> struct tup { template <class E> tup(X, E) requires(!requires(E e) { hit(e); }) {} tup(...) {} static constexpr int n = 7; };
template <> struct tup<void> { tup(...) {} static constexpr int n = 50; };
tup(...) -> tup<void>;
namespace acme { template <class T> int hit(T); }
namespace legacy {
struct S {};
}
int main() { return decltype(tup(1, legacy::S{}))::n; }
