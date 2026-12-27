template <class T> using iter = decltype(T() + 1);
template <class A> concept C = sizeof(A) == 8;
template <class I, bool K = C<I>> struct sub { };
template <class T> using bs = sub<iter<T>>;
template <class A> bs<A> f(A &&);
template <class R> bs<R> g(R &&);
