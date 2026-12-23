template<class T> concept C = sizeof(T) > 0;
template<class T> int f(T x) requires C<decltype(x)> { return 7; }
int a = f(1);
