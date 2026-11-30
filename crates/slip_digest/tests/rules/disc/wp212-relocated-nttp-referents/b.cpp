namespace legacy {
void f(int) {}
template <class U> void ft(U) {}
int v = 1;
template <class T> int vt = 2;
struct C { void m(int) {} int x; };
struct Box { void (*p)(int); int* q; };
}
template <void (*p)(int)> int ei_fn() { return 0; }
template <int& r> int ei_var() { return 0; }
template <void (legacy::C::*p)(int)> int ei_mfn() { return 0; }
template <int legacy::C::*p> int ei_md() { return 0; }
template <legacy::Box b> int ei_box() { return 0; }
template int ei_fn<&legacy::f>();
template int ei_fn<&legacy::ft<int>>();
template int ei_var<legacy::v>();
template int ei_var<legacy::vt<int>>();
template int ei_mfn<&legacy::C::m>();
template int ei_md<&legacy::C::x>();
template int ei_box<legacy::Box{&legacy::f, &legacy::v}>();
