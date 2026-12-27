import json, os, re
# STANDIN: the folder that holds root/ (the tree), work/ and out/. Its name and its parent's never reach a result.
STANDIN = os.path.abspath(os.environ['STANDIN'])
WORK = os.path.dirname(STANDIN)
TREE = os.path.join(STANDIN, 'root')
SLIP = os.environ.get('SLIP', STANDIN + '/bin/slip')
def judged(s):
    """The judged_control report(s) inside a summary."""
    if isinstance(s, dict):
        for k, v in s.items():
            if k == 'judged_control' and isinstance(v, dict): yield v
            else: yield from judged(v)
    elif isinstance(s, list):
        for v in s: yield from judged(v)
def scrub(t):
    # the store's temporary folders, then what is left of absolute roots
    t = re.sub(r'\S*?/store/tmp/[^/\s]+/emitted/(image|source|pre|post)/?', r'<\1>/', t)
    t = re.sub(r'\S*?/store/tmp/[^/\s]+/', '<tmp>/', t)
    t = t.replace(TREE + '/', '').replace(TREE, 'ROOT')
    return t.replace(STANDIN + '/', '<standin>/').replace(WORK + '/', '<work>/')
def cell(t): return scrub(str(t)).replace('\t', ' ').replace('\n', ' ')
