from PIL import Image, ImageDraw, ImageFont, ImageFilter, ImageChops
import os
S=1024
def grad(a,b):
    g=Image.new('RGB',(1,S)); 
    for y in range(S): g.putpixel((0,y),tuple(int(a[i]+(b[i]-a[i])*y/S) for i in range(3)))
    return g.resize((S,S))
def make(small):
    tile=Image.new('L',(S,S),0); ImageDraw.Draw(tile).rounded_rectangle((16,16,S-17,S-17),220,fill=255)
    im=grad((0x1b,0x1b,0x30),(0x0b,0x0b,0x14)).convert('RGBA'); d=ImageDraw.Draw(im)
    if not small:
        glow=Image.new('RGBA',(S,S),(0,0,0,0)); ImageDraw.Draw(glow).ellipse((190,120,834,764),fill=(240,230,200,120)); im.alpha_composite(glow.filter(ImageFilter.GaussianBlur(60)))
    c=(150,110,874,834) if small else (212,140,812,740)
    d=ImageDraw.Draw(im)
    if not small: d.ellipse(c,fill=(0xf0,0xe6,0xc8,255))
    f=ImageFont.truetype('C:/Windows/Fonts/yumindb.ttf', 900 if small else 720)
    g=Image.new('L',(S,S),0); gd=ImageDraw.Draw(g); b=gd.textbbox((0,0),'末',font=f)
    cy=(c[1]+c[3])/2+ (60 if small else 70)
    gd.text(((S-(b[2]-b[0]))/2-b[0], cy-(b[3]-b[1])/2-b[1]),'末',font=f,fill=255,stroke_width=20 if small else 12,stroke_fill=255)
    # The sign is dark on the moon and cream in the night.
    moon=Image.new('L',(S,S),0)
    if not small: ImageDraw.Draw(moon).ellipse(c,fill=255)
    im.paste((0x12,0x12,0x1c,255),mask=ImageChops.multiply(g,moon)); im.paste((0xf0,0xe6,0xc8,255),mask=ImageChops.multiply(g,ImageChops.invert(moon)))
    # One clean cut.
    w=44 if small else 17
    cut=[(40,800),(512,566+w),(990,330),(512,566-w)]
    e=Image.new('L',(S,S),0); ImageDraw.Draw(e).polygon([(0,830),(512,566+w+16),(1024,300),(512,566-w-16)],fill=255)
    im.paste((0x12,0x12,0x1c,255),mask=e)
    ImageDraw.Draw(im).polygon(cut,fill=(0xff,0x4a,0x62,255))
    out=Image.new('RGBA',(S,S),(0,0,0,0)); out.paste(im,mask=tile)
    ring=Image.new('RGBA',(S,S),(0,0,0,0)); ImageDraw.Draw(ring).rounded_rectangle((20,20,S-21,S-21),216,outline=(0x77,0x77,0x9a,150),width=10); out.alpha_composite(ring)
    return out
big,sm=make(False),make(True)
p='assets'; os.makedirs(p,exist_ok=True)
big.resize((512,512),Image.LANCZOS).save(p+'/icon.png')
ims=[(sm if s<=32 else big).resize((s,s),Image.LANCZOS) for s in (16,20,24,32,40,48,64,256)]
ims[-1].save(p+'/shimatsu.ico',sizes=[i.size for i in ims],append_images=ims[:-1])
o=Image.new('RGB',(980,540),(60,60,64)); o.paste(big.resize((512,512)),(10,10),big.resize((512,512)))
x=540
for i in ims[:-1]: o.paste(i,(x,20),i); x+=i.width+12
x=540
for i in ims[:4]: k=i.resize((i.width*5,)*2,0) if i.width<24 else i.resize((i.width*4,)*2,0); o.paste(k,(x,150),k); x+=k.width+8
o.save(os.environ['TEMP']+'/icon-look.png')
