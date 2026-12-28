import struct,zlib,math,pathlib
p=pathlib.Path('src-tauri/icons');p.mkdir(parents=True,exist_ok=True)
def png(n):
 rows=[]
 for y in range(n):
  row=bytearray([0])
  for x in range(n):
   a=x/n;b=y/n
   inside=(max(abs(a-.5)-.32,0)**2+max(abs(b-.5)-.32,0)**2)<.18**2
   pts=[(.17,.52),(.34,.52),(.43,.31),(.56,.70),(.65,.46),(.83,.46)]
   d=2
   for (u,v),(w,h) in zip(pts,pts[1:]):
    t=max(0,min(1,((a-u)*(w-u)+(b-v)*(h-v))/((w-u)**2+(h-v)**2)))
    d=min(d,math.hypot(a-u-t*(w-u),b-v-t*(h-v)))
   row.extend((240,252,255,255) if inside and d<.027 else (int(35+15*b),int(125+70*a),int(225-18*b),255) if inside else (0,0,0,0))
  rows.append(row)
 def chunk(t,d):return struct.pack('!I',len(d))+t+d+struct.pack('!I',zlib.crc32(t+d)&0xffffffff)
 return b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('!2I5B',n,n,8,6,0,0,0))+chunk(b'IDAT',zlib.compress(b''.join(rows)))+chunk(b'IEND',b'')
for n in [32,128]: (p/f'{n}x{n}.png').write_bytes(png(n))
b=png(256);(p/'icon.ico').write_bytes(struct.pack('<HHH',0,1,1)+struct.pack('<BBBBHHII',0,0,0,0,1,32,len(b),22)+b)
