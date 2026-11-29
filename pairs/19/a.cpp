int g(int);
template <class T> int f(T) requires requires { requires sizeof(T) == 4; } { return g(1); }
