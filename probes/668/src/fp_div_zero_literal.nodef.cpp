template<class T> struct X{ static const int m=1.0/0.0>sizeof(T)?3:4; };
int main(){ return 30+int(X<int>::m); }
