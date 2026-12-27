template <class A> concept C = sizeof(A) == 8;
template <class T> using iter = decltype(T() + 1);
template <class I, bool K = C<I>> struct sub { };
template <class T> using bs = sub<iter<T>>;
template <class T, class U> using first = T;
template <class A, class B, class D> bs<first<A, B>> f(A &&, B &&, D &&);
template <class A, class B, class D> bs<first<A, D>> g(A &&, B &&, D &&);
