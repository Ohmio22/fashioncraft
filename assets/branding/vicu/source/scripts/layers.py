import sys, numpy as np, cv2, os
from PIL import Image, ImageDraw
d=np.load(sys.argv[1]); i,p=d['i'],d['p']; out=sys.argv[2]
INK=np.array([11,11,12.]);PAPER=np.array([239,233,220.])
a=np.clip(i+p,0,1); col=(i[...,None]*INK+p[...,None]*PAPER)/np.maximum(a[...,None],1e-4)
x0,y0,s=124,5,820; R=384
sil=np.asarray(Image.open(os.path.join(os.path.dirname(sys.argv[1]),'m_sil.png'))).astype(np.uint8)
sil=cv2.GaussianBlur(cv2.dilate(sil,np.ones((7,7),np.uint8)).astype(np.float32)/255,(0,0),1.5)
a=a*sil
def poly_mask(pts,feather=10):
    m=Image.new('L',(1024,1024),0); ImageDraw.Draw(m).polygon(pts,fill=255)
    m=np.asarray(m).astype(np.float32)/255
    return cv2.GaussianBlur(m,(0,0),feather)
L=[(150,0),(470,0),(470,280),(445,330),(400,385),(330,440),(250,470),(150,470)]
Rr=[(555,0),(840,0),(840,240),(720,318),(640,338),(585,330),(555,300)]
mL=poly_mask(L); mR=poly_mask(Rr)
# ear layers extend 22px into head (dilate the polygon)
def dil(m,px): return cv2.dilate((m>0.5).astype(np.uint8),np.ones((px,px),np.uint8)).astype(np.float32)
mLx=cv2.GaussianBlur(dil(mL,44),(0,0),8); mRx=cv2.GaussianBlur(dil(mR,44),(0,0),8)
def save(alpha,name):
    rgba=np.dstack([np.clip(col,0,255),np.clip(alpha,0,1)*255]).astype(np.uint8)
    im=Image.fromarray(rgba,'RGBA').crop((x0,y0,x0+s,y0+s)).resize((R,R),Image.LANCZOS)
    im.save(os.path.join(out,name),optimize=True)
save(a,'vicu-grabado.png')
save(a*(1-np.maximum(mL,mR)),'vicu-cabeza.png')
save(a*mLx,'vicu-oreja-izq.png')
save(a*mRx,'vicu-oreja-der.png')
print('pivots %', round((350-x0)/s*100,1), round((405-y0)/s*100,1), round((650-x0)/s*100,1), round((325-y0)/s*100,1))
