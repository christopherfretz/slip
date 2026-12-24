namespace acme { template <class T> char begin_of(const T &, int); }
template <class T> long begin_of(const T &, long);
template <class T> using iter = decltype(begin_of(*(T *)0, 0));
template <class A> concept Small = sizeof(A) == 8;
template <class I, bool K = Small<I>> struct range { static constexpr int v = K ? 7 : 50; };
template <class T> using result = range<iter<T>>;
template <class B> result<B> first(B &&);
template <class C> result<C> second(C &&);
namespace legacy {
struct S {};
}
int main() { return decltype(first(legacy::S{}))::v; }
