namespace n { struct S {}; enum E { e }; }
using A = n::S;
typedef const A CA;
using n::S;
A v1;
n::S v2;
S v3;
CA v4;
const n::S v5;
n::E v6 = n::e;
template <class T> struct W { using type = T; T x; };
W<int> v7;
W<A> v8;
W<n::S> v9;
W<A>::type v10;
int v11;
int* v12;
template <class T> struct P { static P self; };
