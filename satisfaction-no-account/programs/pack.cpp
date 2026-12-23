template<class T> concept C = sizeof(T) > 0;
int f(C auto...) { return 7; }
int a = f(1, 'c');
