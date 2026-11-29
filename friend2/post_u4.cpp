namespace acme {
struct Mine { friend void ::legacy::ff(Mine); };
}
namespace legacy {
void ff(acme::Mine);
}
void u() { ff(acme::Mine{}); }
