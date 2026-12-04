// the placement check stays reachable: enumerators of an enumeration defined at file scope. E moves.
namespace legacy { enum E : int; }
enum legacy::E : int { A = 3 };
int u() { return legacy::A; }
int main() { return u(); }
