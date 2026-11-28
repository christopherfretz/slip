// ADL through a template argument, two views. legacy::T and legacy::process move together;
// the call is from a staying context (global). R6a: (i),(ii) hold; (iii) c2 captures `process`
// (the dependency's acme declares it), so R4 qualifies: acme::process(v).
// Qualification does not remove the arrival: acme::process is now a set that contains the
// dependency's template, which is a better match for a non-const lvalue. §6.4's "subset of what
// was offered" is false once home(E) is a populated destination. Loud only at verify (callee).
#include <vector>
namespace acme { template <class C> constexpr int process(C &) { return 2; } }   // dependency
#ifdef POST
namespace acme { struct T {}; constexpr int process(const std::vector<T> &) { return 1; } }
inline int call() { std::vector<acme::T> v; return acme::process(v); }   // R4's edit
#else
namespace legacy { struct T {}; constexpr int process(const std::vector<T> &) { return 1; } }
inline int call() { std::vector<legacy::T> v; return process(v); }       // ADL via the argument
#endif
int main() { return call(); }   // pre 1, post 2
