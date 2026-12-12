namespace outer {
namespace legacy {
inline int f16() { return 1; }
inline int k16() { return 2; }
}
}
int u16() { return outer::legacy::f16() + outer::legacy::k16(); }
