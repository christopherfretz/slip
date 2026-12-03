export module m;
export namespace legacy { }                 // makes the name `legacy` visible to importers
namespace legacy { int internal(); }
