template <class T> concept C = sizeof(T) > 1 && requires(T t) { t + 1; };
template <C T> void f(T);
