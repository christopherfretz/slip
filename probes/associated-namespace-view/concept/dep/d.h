namespace acme { }
template <class T> concept C = requires (T t) { t == t; };
