import numpy as np
z=np.load('/tmp/neon/s.npz'); S=z['S']; w=z['w']
# CIE 1931 2deg analytic fit (Wyman 2013)
def g(x,m,a,b): return np.exp(-0.5*((x-m)*np.where(x<m,a,b))**2)
X=1.056*g(w,599.8,.0264,.0323)+.362*g(w,442.0,.0624,.0374)-.065*g(w,501.1,.0490,.0382)
Y=.821*g(w,568.8,.0213,.0247)+.286*g(w,530.9,.0613,.0322)
Zz=1.217*g(w,437.0,.0845,.0278)+.681*g(w,459.0,.0385,.0725)
# illuminant: D65 approx from planck 6504 w/ smooth daylight
E=(w/1e9)**-5/(np.exp(1.4388e-2/(w*1e-9*6504))-1)
M=np.array([[3.2406,-1.5372,-.4986],[-.9689,1.8758,.0415],[.0557,-.2040,1.0570]])
def rgb(R):
    XYZ=np.stack([(R*E*c).sum(-1) for c in (X,Y,Zz)],-1)/(E*Y).sum()
    white=M@(np.array([(E*c).sum() for c in (X,Y,Zz)])/(E*Y).sum())
    return XYZ@M.T/white
def band(R,a,b): return R[...,(w>=a)&(w<=b)].mean(-1)
b2,b3,b4,b8=[band(S,*q) for q in ((458,523),(543,578),(650,680),(785,899))]
nd=(b8-b4)/(b8+b4+1e-6)
for name,m in (('canopy ndvi>.8',(nd>.8)),('ndvi .6-.8',(nd>.6)&(nd<.8)),('.3-.5',(nd>.3)&(nd<.5)),('<.3',nd<.3)):
    R=S[m]; B=np.array([b4[m].mean(),b3[m].mean(),b2[m].mean()])
    m445=band(R,440,450).mean(); r630=band(R,620,640).mean(); g550=band(R,545,565).mean()
    c=rgb(R.mean(0)); print(name,m.sum(),'bands',B.round(4),'630/550/445',np.round([r630,g550,m445],4),'sRGB',c.round(4),'ratio',(c/B).round(3))
# per-pixel linear fit bands->sRGB for vegetated
m=(nd>.1)&(b3>0.005); A=np.stack([b4[m],b3[m],b2[m]],1); C=rgb(S[m]); T,res,_,_=np.linalg.lstsq(A,C,rcond=None); print(T.T.round(3)); print(np.abs(A@T-C).mean(0), C.mean(0))
print('----')
m=nd>.8; R=S[m].mean(0)
for l in range(400,741,20): print(l, R[np.abs(w-l).argmin()].round(4), end=' | ')
print('\nwhite', (M@(np.array([(E*c).sum() for c in (X,Y,Zz)])/(E*Y).sum())).round(3), 'xy E', [(E*c).sum()/(E*(X+Y+Zz)).sum() for c in (X,Y)])
# Macbeth foliage check (approx tabulated 400..720 step 20)
fl=np.interp(w,range(400,721,20),[.049,.052,.053,.056,.061,.077,.110,.155,.170,.139,.109,.094,.083,.081,.087,.100,.110]) if False else np.interp(w,[400,420,440,460,480,500,520,540,560,580,600,620,640,660,680,700,720],[.049,.048,.050,.054,.060,.075,.119,.145,.135,.112,.093,.084,.078,.080,.110,.180,.240])
print('foliage',rgb(fl).round(3),'expect .095 .150 .056')
