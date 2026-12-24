# ren.py [-l <literals log>] <old> <new> <file>...: rename the namespace in CODE only: the identifier <old> before `::`, or after `namespace`.
# Comments, string and character literals and #include lines stay. Literals that name <old> are logged, never changed.
import re,sys,os
a=sys.argv[1:]; log=None
if a[0]=='-l': log=open(a[1],'a'); a=a[2:]
old,new=a[:2]
TOK=re.compile(r'''//(?:\\\n|[^\n])*|/\*.*?\*/|(?:u8|[uUL])?R"([^()\\\s]{0,16})\(.*?\)\1"|"(?:\\.|[^"\\\n])*"|(?<![0-9A-Za-z_])'(?:\\.|[^'\\\n])+'|^[ \t]*\#[ \t]*(?:include|error|warning|pragma)\b[^\n]*|[A-Za-z_]\w*|::|\s+|.''',re.S|re.M)
n=0
for f in a[2:]:
  t=open(f,encoding='latin-1').read(); T=[m.group(0) for m in TOK.finditer(t)]; out=list(T); assert ''.join(T)==t,f
  sig=[i for i,x in enumerate(T) if not (x.isspace() or x.startswith('//') or x.startswith('/*'))]
  for k,i in enumerate(sig):
    x=T[i]
    if x==old and ((k+1<len(sig) and T[sig[k+1]]=='::' and not (k and T[sig[k-1]]=='::' and k>1 and re.match(r'\w',T[sig[k-2]]) and T[sig[k-2]] not in('return','case','new','delete','const','typename','class','struct','else','throw','friend','using','inline','namespace','static','constexpr','extern','enum','co_return','volatile','template'))) or (k and T[sig[k-1]]=='namespace')): out[i]=new
    elif x==old and k and T[sig[k-1]]=='::' : 
      if log: log.write(f'{f}: BARE {"".join(T[max(0,i-6):i+6])!r}\n')
    elif x[-1:]=='"' and re.search(r'\b'+old+r'(::|\b)',x) and log: log.write(f'{f}:{t[:0].count(chr(10))+"".join(T[:i]).count(chr(10))+1}: {x[:160]}\n')
  s=''.join(out)
  if s!=t:
    n+=1; m=os.stat(f).st_mode; os.chmod(f,m|0o200); open(f,'w',encoding='latin-1').write(s)
print('changed',n,'of',len(a)-2)
