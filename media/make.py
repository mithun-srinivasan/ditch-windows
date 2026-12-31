"""Draws the posters and screenshots in media/ with Chrome.

    python3 media/make.py preview.html /path/to/chrome

preview.html is the `website-preview` artifact of a CI run. It holds the real
screens of the program, so posters never show something that does not exist.
"""

import re,subprocess,sys,os
import tempfile
from pathlib import Path

PREVIEW,C=sys.argv[1:3]
R=Path(__file__).resolve().parent.parent.as_posix();D=tempfile.mkdtemp()
prev=open(PREVIEW,encoding='utf-8').read();P=re.findall(r'(?s)<pre[^>]*>(.*?)</pre>',prev);assert len(P)==2
logo=open(R+'/site/logo.svg',encoding='utf-8').read()
CSS=f'''@font-face{{font-family:Anybody;src:url(file:///{R}/site/fonts/anybody.woff2);font-weight:100 900;font-stretch:50% 150%}}
@font-face{{font-family:Atkinson;src:url(file:///{R}/site/fonts/atkinson.woff2);font-weight:200 800}}
@font-face{{font-family:Mono;src:url(file:///{R}/site/fonts/atkinson-mono.woff2);font-weight:200 800}}
*{{margin:0;box-sizing:border-box}}body{{background:#ffc832;color:#2e2459;font-family:Atkinson;position:relative;overflow:hidden}}
h1{{font:850 1em/.96 Anybody;font-stretch:105%;letter-spacing:-.03em;position:absolute;white-space:nowrap}}
p{{position:absolute;font-weight:500;line-height:1.35}}
.fig{{position:absolute}}.fig svg{{display:block;height:100%}}
.win{{position:absolute;background:#2e2459;color:#fff;border-radius:14px;overflow:hidden;border:4px solid #2e2459}}
pre{{font-family:Consolas,monospace;line-height:1.32;margin:0}}pre span{{padding-block:.2em}}
.foot{{position:absolute;left:0;right:0;bottom:0;background:#2e2459;color:#fff;display:flex;align-items:center;justify-content:space-between}}
.foot b{{color:#ffc832}}.foot code{{font-family:Mono}}'''
def shot(name,w,h,body,scale=1):
    """Renders some HTML to media/NAME.png."""
    f=f'{D}/{name}.html';open(f,'w',encoding='utf-8').write(f'<!doctype html><meta charset=utf-8><style>{CSS}body{{width:{w}px;height:{h}px}}</style>{body}')
    subprocess.run([C,'--headless=new','--disable-gpu','--hide-scrollbars','--allow-file-access-from-files',f'--user-data-dir={D}/prof',f'--force-device-scale-factor={scale}','--virtual-time-budget=3000',f'--window-size={w},{h}',f'--screenshot={R}/media/{name}.png','file:///'+f],capture_output=True,timeout=40)

# A terminal window with one of the screens.
def win(l,t,fs,pre): return f'<div class=win style="left:{l:.0f}px;top:{t}px"><pre style="font-size:{fs}px">{pre}</pre></div>'
W=lambda fs:82*fs*.5498+8
T='Pack your apps, Wi-Fi, fonts, theme and files on Windows. Unpack them on Linux.'
U='mithun-srinivasan.github.io/ditch-windows'
bar=lambda w,h,fs:f'<div class=foot style="height:{h}px;padding:0 {round((w-W(21))/2) if w<1200 else 64}px;font-size:{fs}px;font-weight:750"><span>{U}</span><b>Free. Open source.</b></div>'
fs=21;x=(1080-W(fs))/2

# Instagram and LinkedIn
shot('poster-portrait',1080,1350,f'''<h1 style="left:{x-4:.0f}px;top:54px;font-size:102px">Ditch Windows.<br>Keep your stuff.</h1>
<p style="left:{x:.0f}px;top:312px;font-size:38px;width:440px">{T}</p>
<p style="left:{x:.0f}px;top:592px;font-size:30px;width:440px;font-weight:750">Version 1.0 is out now.</p>
<div class=fig style="height:490px;right:{x+8:.0f}px;top:266px">{logo}</div>{win(x,752,fs,P[1])}{bar(1080,96,28)}''')

# X, Reddit and link previews
shot('poster-landscape',1600,900,f'''<h1 style="left:60px;top:58px;font-size:112px">Ditch Windows.<br>Keep your stuff.</h1>
<p style="left:64px;top:316px;font-size:36px;width:520px">{T}</p>
<p style="left:64px;top:600px;font-size:30px;width:520px;font-weight:750">Version 1.0 is out now.</p>
<div class=fig style="height:375px;left:1166px;top:20px">{logo}</div>{win(1600-64-W(19.5),392,19.5,P[1])}{bar(1600,92,30)}''')

# Stories
shot('poster-story',1080,1920,f'''<h1 style="left:{x-4:.0f}px;top:236px;font-size:102px">Ditch Windows.<br>Keep your stuff.</h1>
<p style="left:{x:.0f}px;top:520px;font-size:40px;width:420px">{T}</p>
<p style="left:{x:.0f}px;top:860px;font-size:32px;width:430px;font-weight:750">Version 1.0 is out now.</p>
<div class=fig style="height:560px;right:{x-6:.0f}px;top:462px">{logo}</div>{win(x,1018,fs,P[1])}
<p style="left:0;top:1706px;font-size:40px;font-weight:750;width:1080px;text-align:center">{U}</p>''')

# The screens on their own, at twice the size
w=round(W(20));h=round(23*20*1.32+8+16)
for n,p in(('tui-home',P[0]),('tui-restore',P[1])):
    shot(n,w,h,f'<style>body{{background:#2e2459!important}}</style><div class=win style="left:0;top:0;border-radius:0">'+f'<pre style="font-size:20px">{p}</pre></div>',2)
