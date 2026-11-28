import sys, numpy as np, cv2, subprocess, os, re
from PIL import Image, ImageDraw
d=np.load(sys.argv[1]); i,p=d['i'],d['p']
wd=sys.argv[2]; x0,y0,s=[int(v) for v in sys.argv[3].split(',')]; tag=sys.argv[4]
sil=np.array(Image.open(os.path.join(wd,'m_sil.png')))>0
D=cv2.GaussianBlur(i.astype(np.float32),(0,0),14)
mass=((D>0.5)&sil).astype(np.uint8)
n,lab,st,cen=cv2.connectedComponentsWithStats(mass)
keep_c=[(312,206),(725,201),(616,278),(413,354),(490,822)]
ink=np.zeros_like(mass,bool)
for k in range(1,n):
    if st[k,4]<1500: continue
    c=cen[k]
    if any(abs(c[0]-a)<12 and abs(c[1]-b)<12 for a,b in keep_c): ink|=(lab==k)
E=cv2.GaussianBlur(i.astype(np.float32),(0,0),4)
eyebox=np.zeros_like(sil); eyebox[440:560,450:640]=True
eye=((E>0.8)&eyebox).astype(np.uint8)
n2,lab2,st2,cen2=cv2.connectedComponentsWithStats(eye)
best=min((k for k in range(1,n2) if st2[k,4]>200), key=lambda k:(cen2[k][0]-540)**2+(cen2[k][1]-495)**2)
ink|=(lab2==best)
F=cv2.GaussianBlur(i.astype(np.float32),(0,0),4)
mbox=np.zeros_like(sil); mbox[600:820,760:930]=True
mm=((F>0.7)&mbox&sil).astype(np.uint8)
n3,lab3,st3,_=cv2.connectedComponentsWithStats(mm)
for k in range(1,n3):
    if st3[k,4]>150: ink|=(lab3==k)
def trace(mask,name):
    m=np.zeros((s,s),bool)
    # pad if box extends outside
    sx0,sy0=max(x0,0),max(y0,0); sx1,sy1=min(x0+s,1024),min(y0+s,1024)
    m[sy0-y0:sy1-y0, sx0-x0:sx1-x0]=mask[sy0:sy1,sx0:sx1]
    pbm=os.path.join(wd,name+'.pbm')
    Image.fromarray(((~m)*255).astype(np.uint8)).convert('1').save(pbm)
    svg=os.path.join(wd,name+'.svg')
    subprocess.run(['potrace',pbm,'-s','-o',svg,'--flat','-t','60','-a','1.15','-O','0.6','-u','1'],check=True)
    t=open(svg).read()
    g=re.search(r'<g transform="([^"]+)"[^>]*>',t).group(1)
    ds=re.findall(r'<path d="([^"]+)"',t,re.S)
    return g,' '.join(x.replace('\n',' ') for x in ds)
gs,ds=trace(sil,'sil2'); gi,di=trace(ink,'ink2')
out=f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {s} {s}"><g transform="{gs}"><path fill="#efe9dc" d="{ds}"/></g><g transform="{gi}"><path fill="#0b0b0c" d="{di}"/></g></svg>'
open(os.path.join(wd,f'vicu-corte-{tag}.svg'),'w').write(out)
print(tag,len(out))
