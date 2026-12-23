template<class T> concept C = sizeof(T) > 0;
template<class T> struct W { T v; bool operator==(const W&) const requires C<T> = default; };
bool e = W<int>{1} == W<int>{1};
