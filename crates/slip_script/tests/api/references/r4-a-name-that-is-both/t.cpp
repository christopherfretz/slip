namespace n {
int f();
int g();
int h();
int k();
}
#define ONCE(x) x
#define BOTH(x) using n::x; int v_##x = x();
#define TWICE(x) namespace a { using n::x; } namespace b { using n::x; }
#define WHOLE(x) using x; int whole = x();
ONCE(using n::f;)
BOTH(g)
TWICE(h)
WHOLE(n::k)
