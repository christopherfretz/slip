namespace acme {
void f(int) {}
template <class U> void ft(U) {}
int v = 1;
template <class T> int vt = 2;
struct C { void m(int) {} int x; };
struct Box { void (*p)(int); int* q; };
}
template <void (*p)(int)> int ei_fn() { return 0; }
template <int& r> int ei_var() { return 0; }
template <void (acme::C::*p)(int)> int ei_mfn() { return 0; }
template <int acme::C::*p> int ei_md() { return 0; }
template <acme::Box b> int ei_box() { return 0; }
template int ei_fn<&acme::f>();
template int ei_fn<&acme::ft<int>>();
template int ei_var<acme::v>();
template int ei_var<acme::vt<int>>();
template int ei_mfn<&acme::C::m>();
template int ei_md<&acme::C::x>();
template int ei_box<acme::Box{&acme::f, &acme::v}>();
