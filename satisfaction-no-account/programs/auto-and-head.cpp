template<class T> concept C = sizeof(T) > 0;
template<class U> int f(U, C auto) { return 7; }
int a = f(1, 2);
