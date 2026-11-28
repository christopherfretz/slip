// A partial specialisation of a dependency's template (DenseMapInfo<Mine<T>*>) in a moving block:
// S1 keeps it in legacy (M3 wrap); its argument and body name the mover from the root (R4).
// A forward declaration of another owned class in a read-only header keeps that class (S1).
namespace legacy { template <class T> struct DenseMapInfo { static constexpr int v = 0; }; }  // dep
namespace legacy { class Fwd; }                                                             // read-only fwd decl
#ifdef POST
namespace acme { template <class T> struct Mine { static constexpr int k = 7; };
} namespace legacy {   // wrap halves (shown as written by M3)
template <class T> struct DenseMapInfo<acme::Mine<T> *> { static constexpr int v = acme::Mine<T>::k; };
class Fwd { public: int x = 1; };
} namespace acme {
constexpr int g() { return legacy::DenseMapInfo<Mine<int> *>::v; }
}
#else
namespace legacy {
template <class T> struct Mine { static constexpr int k = 7; };
template <class T> struct DenseMapInfo<Mine<T> *> { static constexpr int v = Mine<T>::k; };
class Fwd { public: int x = 1; };
constexpr int g() { return DenseMapInfo<Mine<int> *>::v; }
}
#endif
int main() {}
