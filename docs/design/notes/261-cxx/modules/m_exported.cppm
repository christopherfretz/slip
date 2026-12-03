export module m;
export namespace legacy { }          // the namespace name is exported
namespace hidden { }                 // not exported: importers cannot name it
export namespace both { int a(); }   // exported opening: a is exported
namespace both { int b(); }          // plain opening of the same namespace: b has module linkage
