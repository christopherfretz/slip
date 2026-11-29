import sys
p = sys.argv[1]
s = open(p).read()
def rep(old, new):
    global s
    assert s.count(old) == 1, old
    s = s.replace(old, new)
rep("                if nesting_split[r] && root_of[r] == r {\n",
    "                if nesting_split[r] && root_of[r] == r {\n                    eprintln!(\"ZZI MFE1 file={} root={} root_movers={}\", String::from_utf8_lossy(file).rsplit('/').next().unwrap_or(\"\"), ordered[r].0, subtree_movers[r].len());\n")
rep("                    let r = root_of[i];\n                    if subtree_movers[r].is_empty() {\n",
    "                    let r = root_of[i];\n                    eprintln!(\"ZZI SFE1 file={} block={} root={} block_movers={} root_movers={} kind={:?}\", String::from_utf8_lossy(file).rsplit('/').next().unwrap_or(\"\"), ordered[i].0, ordered[r].0, subtree_movers[i].len(), subtree_movers[r].len(), key.2);\n                    if subtree_movers[r].is_empty() {\n")
open(p, 'w').write(s)
