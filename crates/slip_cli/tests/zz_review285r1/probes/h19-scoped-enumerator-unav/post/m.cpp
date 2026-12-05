namespace acme { enum class E { A __attribute__((availability(android, unavailable))) = 1 }; }
int u() { return (int)acme::E::A; }
