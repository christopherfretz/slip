template<class T> struct X{ static const int m=__has_trivial_destructor(T)?3:4; };
int main(){ return 30+int(X<int>::m); }
