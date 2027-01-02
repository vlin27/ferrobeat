import sys,struct,math
d=open(sys.argv[1],'rb').read(); i=d.index(b'data')+8; d=d[i:]
v=[int.from_bytes(d[k:k+3],'little',signed=True)/8388608 for k in range(0,len(d)-2,3*7)]
n=len(v)//8
print(sys.argv[1],len(d),[round(10*math.log10(sum(x*x for x in v[a*n:a*n+n])/n+1e-12),2) for a in range(8)])
