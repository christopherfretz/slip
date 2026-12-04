import sys,re
src,dst=sys.argv[1],sys.argv[2]
s=open(src).read()
def rep(a,b,count=1):
    global s
    assert s.count(a)==count,(a,s.count(a))
    s=s.replace(a,b)
rep("    fn new(planted_wrong: bool) -> Self {\n",
    "    fn new(planted_wrong: bool) -> Self { Self::new_c(planted_wrong, None) }\n\n    fn new_c(planted_wrong: bool, c_name: Option<&str>) -> Self {\n")
rep('''             c_compiler = \\"{clangxx_name}\\"\\ncxx_compiler = \\"{clangxx_name}\\"\\n\\''',
    '''             c_compiler = \\"{c_name}\\"\\ncxx_compiler = \\"{clangxx_name}\\"\\n\\''')
rep("        let corpora_toml = format!(\n", "        let c_name = c_name.unwrap_or(&clangxx_name);\n        let corpora_toml = format!(\n")
rep("                language: Language::Cxx,\n", "                language: if c_name != clangxx_name && *name == \"ok_tu.cpp\" { Language::C } else { Language::Cxx },\n")
s=s.replace("//! Permanent end-to-end", "//! REVIEW PROBE (zz, review-278r1): copy of corpus_migrate.rs with a C-language TU.\n//! Permanent end-to-end",1)
s+=open(sys.argv[3]).read()
open(dst,'w').write(s)
