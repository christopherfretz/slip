namespace legacy {
struct Mine { friend void ff(Mine); };
void ff(Mine);
}
void u() { ff(legacy::Mine{}); }
