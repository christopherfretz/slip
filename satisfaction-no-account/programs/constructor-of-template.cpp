template<class T, class U> concept C = sizeof(T) == sizeof(U);
template<class I> struct R { R(C<I> auto, I) requires (sizeof(I) > 1) {} };
R<int> r(1, 2);
