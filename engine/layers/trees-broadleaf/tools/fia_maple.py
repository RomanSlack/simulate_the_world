"""trees-broadleaf (sp-bigtooth-maple): stand and form statistics of bigtooth maple in the Wasatch counties from FIA.
Output is quoted in docs/research/species/bigtooth-maple.md. FIA records it as a woodland species: DIA is taken at the
root collar over all trunks of one collar (WDLDSTEM counts them). Data: raw/ecology/fia/. Usage: fia_maple.py"""
import numpy as np, pandas as pd
import os
D=os.environ.get("STW_DATA","/data/stw")+"/raw/ecology/fia/"
W=[3,5,11,23,29,33,35,43,45,49,51,57]
t=pd.read_csv(D+"UT_TREE.zip",low_memory=False,usecols="PLT_CN CONDID SUBP COUNTYCD STATUSCD SPCD DIA HT HTCD DIAHTCD WDLDSTEM CR UNCRCD TPA_UNADJ".split())
p=pd.read_csv(D+"UT_PLOT.csv",low_memory=False)
p=p.rename(columns={"CN":"PLT_CN"})[["PLT_CN","PLOT","INVYR","LAT","LON","ELEV"]]
c=pd.read_csv(D+"UT_COND.csv",low_memory=False)
t=t.merge(p,on="PLT_CN",how="left").merge(c[["PLT_CN","CONDID","SLOPE","ASPECT","PHYSCLCD","LIVE_CANOPY_CVR_PCT","BALIVE","CONDPROP_UNADJ"]],on=["PLT_CN","CONDID"],how="left")
q=lambda v:[round(float(a),3) for a in np.nanpercentile(v,[5,10,25,50,75,90,95])]
m=t[(t.SPCD==322)&t.COUNTYCD.isin(W)&(t.STATUSCD==1)]
print("live",len(m),"DIAHTCD",m.DIAHTCD.value_counts(dropna=False).to_dict())
print("WDLDSTEM",m.WDLDSTEM.value_counts(dropna=False).sort_index().to_dict())
m=m.assign(h=m.HT*.3048,e=m.ELEV*.3048,d=m.DIA*.0254)
a=m[(m.h>0)&(m.HTCD==1)]
print("n h",len(a),"h",q(a.h),"weighted by TPA:")
def wq(v,w):
    i=np.argsort(v.values);cw=np.cumsum(w.values[i]);return [round(float(v.values[i][np.searchsorted(cw,x*cw[-1])]),3) for x in (.05,.1,.25,.5,.75,.9,.95)]
b=a[a.TPA_UNADJ>0]
print(" h",wq(b.h,b.TPA_UNADJ)," d",wq(b.d,b.TPA_UNADJ))
for lo,hi in((0,3),(3,5),(5,8),(8,12),(12,20)):
    x=a[(a.h>=lo)&(a.h<hi)]
    if len(x): print(lo,hi,len(x),"d/h",q(x.d/x.h),"UNCR",q(x.UNCRCD),"CR",q(x.CR),"stems",q(x.WDLDSTEM) if x.WDLDSTEM.notna().any() else None)
print("elev plots",q(m.drop_duplicates("PLT_CN").e))
# plots, density
k=m[m.TPA_UNADJ>0].groupby("PLT_CN").agg(tph=("TPA_UNADJ",lambda s:s.sum()*2.471),e=("e","first"),asp=("ASPECT","first"),sl=("SLOPE","first"),cov=("LIVE_CANOPY_CVR_PCT","first"),phys=("PHYSCLCD","first"))
al=t[(t.STATUSCD==1)&(t.TPA_UNADJ>0)].groupby("PLT_CN").TPA_UNADJ.sum()*2.471
k["share"]=k.tph/al.reindex(k.index)
print("plots with maple",len(k),"tph",q(k.tph),"share",q(k.share))
d=k[k.share>.5]; print("dominant",len(d),"tph",q(d.tph),"cover",q(d["cov"]),"elev",q(d.e),"slope",q(d.sl),"phys",d.phys.value_counts().to_dict())
print("aspect oct",np.histogram(d.asp[d.sl>5],np.arange(0,361,45))[0], "all plots",np.histogram(c.ASPECT[c.SLOPE>5],np.arange(0,361,45))[0])
# stems within a 7.3 m subplot
s=m[m.DIA>=5].groupby(["PLT_CN","SUBP"]).size(); print("over 12.7cm per subplot (168 m2)",q(s), "max",s.max())
# seedlings
sd=pd.read_csv(D+"UT_SEEDLING.csv",low_memory=False); sd=sd[(sd.SPCD==322)&sd.PLT_CN.isin(k.index)]
print("seedling cols",[x for x in sd.columns if "TPA" in x or "COUNT" in x]); g=sd.groupby("PLT_CN").TPA_UNADJ.sum()*2.471; print("seedling/ha",len(g),q(g))
v=pd.read_csv(D+"UT_P2VEG_SUBPLOT_SPP.csv",low_memory=False); print(v.columns.tolist())
x=v[v.VEG_FLDSPCD=="ACGR3"]; print(len(x)); print(x.groupby(["GROWTH_HABIT_CD","LAYER"]).COVER_PCT.describe() if len(x) else "")
print("=====2")
e=a[a.WDLDSTEM.notna()&(a.DIA>=5)]
print("over 12.7 cm DRC: n",len(e),"stems>=2",(e.WDLDSTEM>=2).mean(),">=4",(e.WDLDSTEM>=4).mean(), "hist",e.WDLDSTEM.clip(upper=9).value_counts().sort_index().to_dict())
mm=e[e.WDLDSTEM>=2]; print(" multi: n",len(mm),"h",q(mm.h),"d",q(mm.d),"d/h",q(mm.d/mm.h),"unc",q(mm.UNCRCD)); o=e[e.WDLDSTEM==1]; print(" single d/h",q(o.d/o.h),"unc",q(o.UNCRCD),"h",q(o.h))
# stems per ha
print(" share of STEMS in multi", (mm.WDLDSTEM.sum())/e.WDLDSTEM.sum())
# plot top height, canopy
top=a[a.PLT_CN.isin(d.index)].groupby("PLT_CN").h.agg(lambda s:s.nlargest(5).mean()); print("mean of 5 tallest in maple stands",q(top))
for lo,hi in((1400,1700),(1700,1900),(1900,2100),(2100,2300),(2300,2600)):
    z=top[(d.e.reindex(top.index)>=lo)&(d.e.reindex(top.index)<hi)]
    if len(z)>4: print(lo,hi,len(z),q(z))
s=a[a.TPA_UNADJ>0]; 
ba=t[(t.STATUSCD==1)&(t.SPCD==322)&(t.TPA_UNADJ>0)]; ba=(ba.TPA_UNADJ*2.471*np.pi/4*(ba.DIA*.0254)**2).groupby(ba.PLT_CN).sum(); print("BA m2/ha maple stands",q(ba.reindex(d.index)))
L=a.assign(slo=a.SLOPE); 
hv=[]; print("valley/draw etc PHYSCLCD 12 dry slopes 22 rolling 23 moist slopes&coves 24 small drainages")
for ph in (12,22,23,24):
    z=top[d.phys.reindex(top.index)==ph]; 
    if len(z): print(ph,len(z),q(z), "cover",q(d["cov"][d.phys==ph]))
print("=====3")
g=a[(a.TPA_UNADJ>0)&a.PLT_CN.isin(d.index)].copy()
print("maple-dominated: h by TPA",wq(g.h,g.TPA_UNADJ))
g["r"]=g.h/g.PLT_CN.map(top)
n5=g.groupby("PLT_CN").size(); g5=g[g.PLT_CN.map(n5)>=10]
print("h over top height, plots with 10+ trees",g5.PLT_CN.nunique(),wq(g5.r,g5.TPA_UNADJ),"mean",np.average(g5.r,weights=g5.TPA_UNADJ))
sm=a[a.WDLDSTEM.notna()&(a.DIA<5)]
print("under 12.7 cm n",len(sm),"stems>=2",(sm.WDLDSTEM>=2).mean(), (sm.WDLDSTEM.clip(upper=5)).value_counts(normalize=True).sort_index().to_dict())
print("over 12.7 cum",e.WDLDSTEM.value_counts(normalize=True).sort_index().cumsum().round(3).to_dict())
inn=d.tph/(d["cov"]/100); print("density inside canopy /ha",q(inn))
r=(ba.reindex(d.index)*1e-4*2160); print("LAI over ground",q(r)," inside canopy",q(r/(d["cov"]/100)))
print("tph>=12.7 in maple stands",q(g[g.DIA>=5].groupby("PLT_CN").TPA_UNADJ.sum()*2.471))
print("mean BA inside", (ba.reindex(d.index).sum()/ (d["cov"]/100).sum()), "ratio of sums density", d.tph.sum()/(d["cov"]/100).sum(), "LAI ratio of sums", r.sum()/(d["cov"]/100).sum())
asp=c[(c.SLOPE>5)&c.PLT_CN.isin(p.PLT_CN[(p.ELEV*.3048).between(1650,2400)])&c.COUNTYCD.isin(W)]
allh=np.histogram(asp.ASPECT,np.arange(0,361,45))[0]; mh=np.histogram(d.asp[d.sl>5],np.arange(0,361,45))[0]
print("aspect share maple-stand plots over all plots in zone",np.round(mh/allh,3),mh,allh)
print("=====4")
g["w"]=g.TPA_UNADJ*g.h**2
for lo,hi in((2,3),(3,6),(6,30)):
    x=g[(g.h>=lo)&(g.h<hi)]; print("class",lo,hi,"crown-area weighted mean height",round(np.average(x.h,weights=x.w),2),"share of crown area",round(x.w.sum()/g.w.sum(),2))
