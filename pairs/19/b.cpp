int g(int);
template <class T> int f(T) requires requires { requires sizeof(T) == 8; } { return g(1); }
