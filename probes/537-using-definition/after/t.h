namespace old::split { inline int spare(){ return 2; } }
namespace acme::split { inline int moved(){return 4;} }
namespace acme { struct A {}; struct B {}; struct C {}; namespace sub { B f(C &); } }  namespace old { using ::acme::A; }   namespace old { using ::acme::C; }   namespace old { using ::acme::B; }   namespace old::sub { using ::acme::sub::f; }
