import os, sys
from PIL import Image
import numpy as np
SRC=os.path.join(os.path.dirname(os.path.abspath(__file__)),'..','..','..','fashioncraft-icon.png')
INK=np.array([0x0b,0x0b,0x0c],float); PAPER=np.array([0xef,0xe9,0xdc],float); FIELD=np.array([0xdd,0x2c,0xce],float)
def shares():
    im=Image.open(SRC).convert('RGBA'); a=np.asarray(im).astype(float)
    rgb=a[...,:3]; alpha=a[...,3]/255
    # barycentric in RGB: rgb = i*INK + p*PAPER + f*FIELD, i+p+f=1 (least squares)
    M=np.stack([INK-FIELD,PAPER-FIELD],1)  # 3x2
    rhs=(rgb-FIELD).reshape(-1,3).T
    sol,_,_,_=np.linalg.lstsq(M,rhs,rcond=None)
    i=sol[0].reshape(rgb.shape[:2]); p=sol[1].reshape(rgb.shape[:2])
    i=np.clip(i,0,1); p=np.clip(p,0,1)
    s=i+p; over=s>1; i[over]/=s[over]; p[over]/=s[over]
    f=1-i-p
    return i,p,f,alpha
if __name__=='__main__':
    i,p,f,al=shares()
    np.savez_compressed(sys.argv[1],i=i,p=p,f=f,a=al)
    print('ok', i.mean(), p.mean(), f.mean())
