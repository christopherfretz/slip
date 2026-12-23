constexpr char os[3]={};
template<class T> struct X{ static const int m=__builtin_dynamic_object_size(os,0)+0*sizeof(T); };
int main(){ return 30+int(X<int>::m); }
