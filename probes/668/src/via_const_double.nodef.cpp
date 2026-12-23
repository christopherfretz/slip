const double g=1e308*10;
template<class T> struct X{ static const int m=g>sizeof(T)?3:4; };
int main(){ return 30+int(X<int>::m); }
