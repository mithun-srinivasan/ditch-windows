"""Draws assets/icon.ico, the icon of ditch-windows.exe, from site/icon.svg.

    python3 site-src/icon.py /path/to/chrome        # from the project folder

Chrome draws each size on its own, which is sharper than shrinking one picture.
Small sizes are stored as bitmaps and the largest as PNG, as Windows expects.
"""

import struct
import subprocess
import sys
import tempfile
import zlib

C = sys.argv[1]
D = tempfile.mkdtemp().replace("\\", "/")
s = open("site/icon.svg", encoding="utf-8").read()


def shot(n):
    """The logo in n by n pixels, as rows of RGBA bytes."""
    h=f'{D}/i{n}.html';open(h,'w',encoding='utf-8').write('<style>*{margin:0}svg{display:block}</style>'+s.replace('<svg',f'<svg width="{n}" height="{n}"',1))
    subprocess.run([C,'--headless=new','--disable-gpu','--hide-scrollbars','--default-background-color=00000000',f'--user-data-dir={D}/prof','--window-size=600,600',f'--screenshot={D}/i{n}.png','file:///'+h],capture_output=True,timeout=30)
    d=open(f'{D}/i{n}.png','rb').read();w,ht,bd,ct=struct.unpack('>IIBB',d[16:26]);assert bd==8 and ct==6,(bd,ct)
    p=8;z=b''
    while p<len(d):
        l,=struct.unpack('>I',d[p:p+4]);
        if d[p+4:p+8]==b'IDAT':z+=d[p+8:p+8+l]
        p+=12+l
    r=zlib.decompress(z);st=w*4;prev=bytearray(st);rows=[]
    for y in range(n):
        f=r[y*(st+1)];b=bytearray(r[y*(st+1)+1:(y+1)*(st+1)])
        for i in range(st):
            a=b[i-4] if i>3 else 0;u=prev[i];c=prev[i-4] if i>3 else 0
            if f==1:b[i]=(b[i]+a)&255
            elif f==2:b[i]=(b[i]+u)&255
            elif f==3:b[i]=(b[i]+(a+u)//2)&255
            elif f==4:
                q=a+u-c;pa,pb,pc=abs(q-a),abs(q-u),abs(q-c);b[i]=(b[i]+(a if pa<=pb and pa<=pc else u if pb<=pc else c))&255
        prev=b;rows.append(bytes(b[:n*4]))
    return rows

def png(rows,n):
    """Packs rows into a PNG file."""
    ch=lambda t,x:struct.pack('>I',len(x))+t+x+struct.pack('>I',zlib.crc32(t+x))
    return b'\x89PNG\r\n\x1a\n'+ch(b'IHDR',struct.pack('>IIBBBBB',n,n,8,6,0,0,0))+ch(b'IDAT',zlib.compress(b''.join(b'\0'+r for r in rows),9))+ch(b'IEND',b'')

def bmp(rows,n):
    """Packs rows into the bitmap format that is used inside .ico files."""
    px=b''.join(bytes(v for i in range(0,n*4,4) for v in(r[i+2],r[i+1],r[i],r[i+3])) for r in reversed(rows))
    return struct.pack('<IiiHHIIiiII',40,n,n*2,1,32,0,len(px),0,0,0,0)+px+bytes(((n+31)//32*4)*n)

# Put all sizes into one file.
Z=[16,20,24,32,48,64,256];I=[]
for n in Z: r=shot(n);I.append(png(r,n) if n==256 else bmp(r,n))
o=struct.pack('<HHH',0,1,len(Z));off=6+16*len(Z)
for n,b in zip(Z,I): o+=struct.pack('<BBBBHHII',n%256,n%256,0,0,1,32,len(b),off);off+=len(b)
open('assets/icon.ico','wb').write(o+b''.join(I));print(len(o)+sum(map(len,I)))
