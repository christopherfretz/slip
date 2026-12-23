struct R{ double v=1e308; double w=v*10; };
template<class T> struct X{ static const int m=R().w>sizeof(T)?3:4; };
int main(){ return 30+int(X<int>::m); }
