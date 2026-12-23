#include <typeinfo>
template<class T> struct X{ static const int m=&typeid(T)==&typeid(int)?3:3; };
int main(){ return 30+int(X<int>::m); }
