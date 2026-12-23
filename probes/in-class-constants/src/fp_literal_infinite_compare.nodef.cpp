template<class T> struct X{ static const int m=1e400>sizeof(T)?3:4; };
int main(){ return 30+int(X<int>::m); }
