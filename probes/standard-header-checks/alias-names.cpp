template <class T> using iter = decltype(T() + 1);
template <class A> concept Small = sizeof(A) == 8;
template <class I, bool K = Small<I>> struct range {};
template <class T> using result = range<iter<T>>;
template <class B> result<B> first(B &&);
template <class C> result<C> second(C &&);
namespace legacy {
struct S {};
}
int main() { return 0; }
