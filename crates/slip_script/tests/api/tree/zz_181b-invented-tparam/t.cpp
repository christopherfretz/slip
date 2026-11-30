template <class T> concept C = true;
template <class T> concept D = requires(T a) { { a } -> C; };
template <class T> int f(T t) requires requires { { t } -> C; } { return 0; }
