namespace a { namespace i { int v; } }
using namespace a::i;
int use_i = a::i::v;

enum class E { e };
using enum E;
E use_e;

class X;
class X;
X* use_x;

struct Y {};
struct F1 { friend struct Y; };
Y use_y;

struct Z { void m(); };
struct F2 { friend void Z::m(); };
Z use_z;

template <class T> concept C = true;
static_assert(C<int>);

template <class T> void tf(T) {}
template void tf<int>(int);
void use_tf() { tf(1L); }

template <class T> struct S {};
template struct S<int>;
S<long> use_s;

template <class T> struct S2 {};
template <> struct S2<int>;
S2<long> use_s2;

namespace b { struct W {}; void f(int); }
using b::W;
using b::f;
b::W use_w;
void use_f() { b::f(1); }

template <class T> concept C2 = true;
template <C2 T> void use_c(T);

template <class T> struct S3 {};
template <> struct S3<int> {};
S3<long> use_s3;
