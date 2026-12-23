template<class T> concept C = sizeof(T) > 0;
template<class T> int w(T t) { return [](T) requires C<T> { return 7; }(t); }
int a = w(1);
