template<class T> concept C = sizeof(T) > 0;
template<C... T> int f(T...) { return 7; }
int a = f(1, 'c');
