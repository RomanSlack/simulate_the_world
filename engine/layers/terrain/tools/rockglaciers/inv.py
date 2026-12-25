import struct,zipfile,sys,math,json,collections
z=zipfile.ZipFile(sys.argv[1]); p=sys.argv[2]
n={k:[x for x in z.namelist() if x.endswith(k)][0] for k in('.shp','.dbf','.prj')}
print(z.read(n['.prj']).decode()[:300])
d=z.read(n['.dbf']); nr,hl,rl=struct.unpack('<IHH',d[4:12]); F=[];o=32
while d[o]!=13:
    F.append((d[o:o+11].split(b'\0')[0].decode(),d[o+16]));o+=32
R=[]
for i in range(nr):
    q=hl+i*rl+1; r={}
    for a,w in F: r[a]=d[q:q+w].decode('latin1').strip(); q+=w
    R.append(r)
print(len(F),[f[0] for f in F][:80]); print(list(R[0].items())[:40])
s=z.read(n['.shp']);o=100;P=[]
while o<len(s):
    _,L=struct.unpack('>II',s[o:o+8]);b=s[o+8:o+8+2*L];o+=8+2*L
    if struct.unpack('<I',b[:4])[0]==0: P.append(None);continue
    np_,nt=struct.unpack('<II',b[36:44]);q=44+4*np_
    P.append([struct.unpack('<dd',b[q+16*k:q+16*k+16]) for k in range(nt)])
print(P[0][:3]); json.dump([R,P],open(sys.argv[3],'w'))
