int g(int);
template <class T> concept C = requires { requires sizeof(T) == 4; };
