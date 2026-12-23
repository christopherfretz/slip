template<class T> concept C = sizeof(T) > 0;
int f(auto x) requires C<decltype(x)> { return 7; }
int a = f(1);
