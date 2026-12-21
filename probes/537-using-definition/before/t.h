namespace old::split { inline int spare(){ return 2; } }
namespace old::split { inline int moved(){return 4;} }
namespace old { struct A {}; struct B {}; struct C {}; namespace sub { B f(C &); } }
