namespace acme { template <class T> int ef() { int lf(T *); return lf(nullptr); } }
namespace legacy { template <class T> int mf() { int lg(T *); return lg(nullptr); } int u() { return acme::ef<int>() + mf<int>(); } }
