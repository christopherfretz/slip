// An alias passes a decltype type to a template whose default argument checks a
// concept.
template <class T> using Iter = decltype(T() + 1);
template <class A> concept C = sizeof(A) == 8;
template <class I, bool K = C<I>> struct Sub {};
template <class T> using Bs = Sub<Iter<T>>;
template <class A> Bs<A> f(A &&);
template <class R> Bs<R> g(R &&);
int main() {}
