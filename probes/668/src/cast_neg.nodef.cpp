template<class T> struct X{ static const unsigned m=unsigned(-1)>sizeof(T)?3:4; };
int main(){ return 30+int(X<int>::m); }
