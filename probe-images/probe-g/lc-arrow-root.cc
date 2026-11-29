struct S { int* operator->(); bool operator>(int); bool operator>>(int); };
template <auto F> struct X {};
X<&S::operator->
/*INS*/
> x;
