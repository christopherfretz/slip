#!/usr/bin/env bash
# hand-def.sh ROOT
#
# The hand edits for StaticAnalyzer/Core/Analyses.def, in its users: where a macro names what another macro of
# the same argument declares, the qualifier is in the macro's own body, so the argument can stay a plain name.
set -euo pipefail
cd "$(realpath "$1")/src/clang"
python3 -I - <<'PY'
def edit(path, pairs):
    t = open(path).read()
    for old, new in pairs:
        assert t.count(old) == 1, (path, old, t.count(old))
        t = t.replace(old, new)
    open(path, 'w').write(t)


purge = '#define ANALYSIS_PURGE(NAME, CMDFLAG, DESC)'
inline = '#define ANALYSIS_INLINING_MODE(NAME, CMDFLAG, DESC)'
bar = ' ' * 67 + '\\\n'
edit('lib/Frontend/CompilerInvocation.cpp', [
    (purge + ' ' * 36 + '\\\n  case NAME:' + bar, purge + ' ' * 36 + '\\\n  case AnalysisPurgeMode::NAME:' + bar[19:]),
    (inline + ' ' * 28 + '\\\n  case NAME:' + bar, inline + ' ' * 28 + '\\\n  case AnalysisInliningMode::NAME:' + bar[22:]),
    (purge + ' \\\n      .Case(CMDFLAG, NAME)', purge + ' \\\n      .Case(CMDFLAG, AnalysisPurgeMode::NAME)'),
    (inline + ' \\\n      .Case(CMDFLAG, NAME)', inline + ' \\\n      .Case(CMDFLAG, AnalysisInliningMode::NAME)')])
edit('lib/StaticAnalyzer/Frontend/AnalysisConsumer.cpp', [
    ('    CREATEFN(Opts.getDiagOpts(), PathConsumers, OutDir, PP, CTU,              \\\n',
     '    ento::CREATEFN(Opts.getDiagOpts(), PathConsumers, OutDir, PP, CTU,        \\\n')])
PY
git add lib/Frontend/CompilerInvocation.cpp; git commit -qm 'The purge and inlining modes are named through their enumerations'
git add lib/StaticAnalyzer/Frontend/AnalysisConsumer.cpp; git commit -qm 'The diagnostic consumers of the list are called with their namespace'
git log --oneline -2
