import os,sys
# img.py <run dir> <relative file> <lo line> <hi line>: that part of each stored version
B=sys.argv[1]+'/st/blobs/'; f='$BUILD/corpus/llvm/src/clang/'+sys.argv[2]; lo,hi=int(sys.argv[3]),int(sys.argv[4])
head=open(f).read().split('\n')[0]
for m,b,t in sorted((os.path.getmtime(B+b),b,open(B+b,errors='replace').read()) for b in os.listdir(B)):
    if t.startswith(head): print('--',b[:8]); print('\n'.join(t.split('\n')[lo-1:hi]))
