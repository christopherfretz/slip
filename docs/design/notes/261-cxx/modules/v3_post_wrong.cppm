export module m;
namespace acme { }                          // `export` lost on the move
namespace acme { int internal(); }
