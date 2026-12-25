"""cost_count.py IN.slang OUT.slang: sun_vis.slang that writes its work counts (8 of them, by pixel in a 4 x 2 tile) into light.sun_vis; -1 is sky. Read by cost_lighting.py."""
import sys,re
s=open(sys.argv[1]).read()
def r(a,b,n=None):
    global s
    c=s.count(a); assert c>=1 if n is None else c==n,(c,a); s=s.replace(a,b)
s=s.replace('struct SunUniform\n{','static float C0,C1,C2,C3,C4,C5,C6,C7;\nstatic int2 CP;\nstruct SunUniform\n{',1)
if 'HorizonDesc d = horizon_descs[i];' in s: r('HorizonDesc d = horizon_descs[i];','C0+=1.0; HorizonDesc d = horizon_descs[i];',1)
else: r('float4 o = horizon_descs[i].origin;','C0+=1.0; float4 o = horizon_descs[i].origin;',1)
r('float2 local = ns.f0 + dcell * s;','C1+=1.0; float2 local = ns.f0 + dcell * s;',1)
r('float hh = hp_height(' if 'float hh = hp_height(' in s else 'float rise = hp_height(', 'C2+=1.0; '+('float hh = hp_height(' if 'float hh = hp_height(' in s else 'float rise = hp_height('),1)
r('uint4 e = hp_table[i];','C3+=1.0; uint4 e = hp_table[i];',1)
r('            float t = dt * (float(i) + jitter);','            C4+=1.0; float t = dt * (float(i) + jitter);',1)
r('            if (c.w <= 0.0 || any(pxf < 0.0)','            if (all(int2(pxf)==CP)) C5+=1.0; CP=int2(pxf);\n            if (c.w <= 0.0 || any(pxf < 0.0)',1)
r('            ns.lev = lev_h + uint(k);','            C6 += float(n - k); ns.lev = lev_h + uint(k);',1)
r('    uint2 px = uint2(i.pos.xy);\n    FsOut o;','    C0=0.0;C1=0.0;C2=0.0;C3=0.0;C4=0.0;C5=0.0;C6=0.0;C7=0.0;CP=int2(-1,-1);\n    uint2 px = uint2(i.pos.xy);\n    FsOut o;',1)
r('        o.sun_vis = 1.0;\n','        o.sun_vis = -1.0;\n',1)
r('    o.sun_vis = v;','    uint cq=(px.x&3u)+4u*(px.y&1u); C7 = min(vm,vh)*vcloud > 0.0 ? 1.0 : 0.0;\n    o.sun_vis = cq==0u?C0:cq==1u?C1:cq==2u?C2:cq==3u?C3:cq==4u?C4:cq==5u?C5:cq==6u?C6:C7;',1)
open(sys.argv[2],'w').write(s)
