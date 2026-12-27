# usage: count_strings.py <summary.json>
# WP-628: changed declarations and literals of a run, by file.
import json,sys,collections
s=json.load(open(sys.argv[1]))['strings']
print('declarations',s['changed'],'literals',s['markers'],'unread',s.get('unread',False))
f=collections.Counter()
for r in s['listed']: f[r['file'].rsplit('/',1)[-1]]+=r['count']
for k,n in f.most_common(20): print(n,k)
