#!/usr/bin/env python3
"""Mean of the slope cover model (ADR 0104): samples the noise terms of shaders/slope_cover.slang and
fits the weights of its `mean` as functions of moisture and steepness. Run after changing the
thresholds there; prints the constants and the error of the fit.  tools/slope_cover_mean.py"""
import numpy as np
import numpy as np
from scipy.optimize import least_squares
rng=np.random.default_rng(1); N=60000
def ss(a,b,x): t=np.clip((x-a)/(b-a),0,1); return t*t*(3-2*t)
C,R=rng.normal(size=(2,N)); c1,t1=1.55*(np.abs(rng.normal(size=(2,N)))-.8)
forb,straw,shrub,earth=map(np.array,((.08,.1,.036),(.24,.182,.092),(.042,.053,.02),(.17,.127,.084)))
Y=np.array([.2126,.7152,.0722])
def weights(m1,sn,k=(1,1,1,1)):
    ch,r,cl,tu=C*k[0],R*k[1],c1*k[2],t1*k[3]
    moist=m1+.13*(.55*ch+.45*r)+.05*tu
    lost=np.sqrt(.08+.35*(1-k[0])+.35*(1-k[1])+.5*(1-k[2]))
    cu=1-ss(.30-.16*lost,.62+.16*lost,moist)
    br=ss(-.55*lost,.35+.75*lost,.62*cl+.45*r+.3*ch+.22*tu+3.2*(moist-.66)+.45-.15)
    so=ss(.15-.4*lost,1+.8*lost,-.6*r-.35*ch+.45*tu+.3*cl+2.6*(.36-moist)+.8*(sn-.62))
    return np.array([(br).mean(),(so*(1-br)).mean(),(cu*(1-so)*(1-br)).mean()])
col=lambda w: w[0]*shrub+w[1]*earth+w[2]*straw+(1-w.sum())*forb
S = (.3, .5, .7, .85)
# fit logistic conditional weights
sg=lambda x:1/(1+np.exp(-x))
pts=[(m,s) for m in np.arange(.1,1.15,.05) for s in S]; T=np.array([weights(*p) for p in pts]); m=np.array([p[0] for p in pts]); s=np.array([p[1] for p in pts])
def f(p):
    b=sg(p[0]*(m-p[1])); e=p[2]*sg(p[3]*(p[4]-m)+p[5]*(s-.62)); c=sg(p[6]*(p[7]-m)); return np.array([b,e*(1-b),c*(1-e)*(1-b)]).T
r=least_squares(lambda p:(f(p)-T).ravel(),[8,.6,.9,6,.4,2,10,.45]); print('fit',r.x.round(3).tolist(),'max err weight',np.abs(f(r.x)-T).max().round(3))
F=f(r.x); ye=np.array([col(a)@Y/(col(b)@Y) for a,b in zip(F,T)]); print('mean Y ratio fit/true',ye.min().round(3),ye.max().round(3))
