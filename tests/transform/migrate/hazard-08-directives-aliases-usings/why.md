03 §7 hazard 8, 09 §7 U1–U3: using-directives, namespace aliases, and
using-declarations naming moved namespaces/entities are retargeted or respelled
together so every downstream reference stays valid.
Pre-image: owned `legacy::a::x`, `legacy::b::y`, `legacy::c::z` accessed through
`using namespace legacy::a;`, `namespace B = legacy::b;`, and `using legacy::c::z;`.
Post-image: all three retargeted/respelled to `acme::`, sum still equals 6.
