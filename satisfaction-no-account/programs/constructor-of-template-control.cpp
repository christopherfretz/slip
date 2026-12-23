template<class T, class U> concept C = sizeof(T) == sizeof(U);
template<class I> struct R { template<C<I> T> R(T, I) requires (sizeof(I) > 1) {} };
R<int> r(1, 2);
