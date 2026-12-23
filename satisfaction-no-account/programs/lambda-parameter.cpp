template<class T> concept C = sizeof(T) > 0;
int a = [](C auto) { return 7; }(1);
