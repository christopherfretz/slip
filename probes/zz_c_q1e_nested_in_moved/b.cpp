namespace acme { template <class T> struct Outer { struct Inner { friend int hf(Inner) { return 1; } }; struct Mid { struct In2 { friend int hg(In2, T) { return 2; } }; }; }; }
namespace acme { struct Tag {}; Outer<Tag>::Inner oi; Outer<Tag>::Mid::In2 om; int u() { return hf(oi) + hg(om, Tag{}); } }
