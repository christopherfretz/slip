#pragma once
namespace legacy { namespace lib {
template <class T> struct Probe { int n = 0; };
template <class T> struct Clock { static Probe<T>& probe(); };
} }
// Call at file scope: defines the probe of Clock<T> and touches it before main.
#define MAKE_PROBE(T) \
namespace legacy { namespace lib { \
    template <> Probe<T>& Clock<T>::probe() { static Probe<T> p; return p; } \
namespace { \
    template <class X> class Touch; \
    template <> class Touch<T> { static Touch<T> t_; Touch() { (void)Clock<T>::probe(); } }; \
    Touch<T> Touch<T>::t_; \
} } }
