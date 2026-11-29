namespace acme {
struct Mine { friend void ff(Mine); };
}
namespace legacy {
void ff(acme::Mine);
}
void u() { legacy::ff(acme::Mine{}); ff(acme::Mine{}); }
