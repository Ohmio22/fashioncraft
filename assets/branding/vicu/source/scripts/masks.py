import sys, numpy as np, cv2
from PIL import Image
d=np.load(sys.argv[1]); i,p,f=d['i'],d['p'],d['f']
out=sys.argv[2]
sil=((i+p)>0.5).astype(np.uint8)*255
sil=cv2.morphologyEx(sil,cv2.MORPH_CLOSE,np.ones((9,9),np.uint8))
sil=cv2.GaussianBlur(sil,(0,0),3); sil=(sil>127).astype(np.uint8)*255
# keep largest component
n,lab,st,_=cv2.connectedComponentsWithStats(sil)
k=1+np.argmax(st[1:,cv2.CC_STAT_AREA]); sil=((lab==k)*255).astype(np.uint8)
# fill holes
inv=255-sil; n,lab,st,_=cv2.connectedComponentsWithStats(inv)
bg=lab[0,0]; holes=(lab!=bg)&(inv>0); sil[holes]=255
Image.fromarray(sil).save(out+'_sil.png')
for sig,th in [(10,0.55),(14,0.5),(18,0.48)]:
    D=cv2.GaussianBlur(i.astype(np.float32),(0,0),sig)
    m=((D>th)&(sil>0)).astype(np.uint8)*255
    Image.fromarray(m).save(f'{out}_ink_{sig}_{th}.png')
    # preview composite
    rgb=np.zeros(i.shape+(3,),np.uint8); rgb[:]=(0x1f,0x20,0x23)
    rgb[sil>0]=(0xef,0xe9,0xdc); rgb[m>0]=(0x0b,0x0b,0x0c)
    Image.fromarray(rgb).resize((256,256),Image.LANCZOS).save(f'{out}_prev_{sig}_{th}.png')
print('ok')
