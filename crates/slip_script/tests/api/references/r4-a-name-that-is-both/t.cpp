namespace n {
int f();
int g();
int h();
}
#define ONCE(x) x
#define BOTH(x) using n::x; int v_##x = x();
#define TWICE(x) namespace a { using n::x; } namespace b { using n::x; }
ONCE(using n::f;)
BOTH(g)
TWICE(h)
