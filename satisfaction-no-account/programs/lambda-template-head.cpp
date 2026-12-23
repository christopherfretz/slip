template<class T> concept C = sizeof(T) > 0;
int a = []<C T>(T) { return 7; }(1);
