import struct,sys,olefile
SIZES={1:10,5:472,0x0b:80,0x13:94,0x15:210,0x18:2496,0x19:258,0x1a:36,0x1c:30,0x28:26,0x11:4,0x2f:508,0x31:46,0x14:334,0x0c:164}
def load(path):
    b=open(path,'rb').read()
    if b[:8]==bytes.fromhex('d0cf11e0a1b11ae1'):
        return olefile.OleFileIO(path).openstream('PageMaker').read()
    return b
class PM:
    def __init__(s,d):
        s.d=d; s.be = d[6:8]==b'\x99\xff'; s.e='>' if s.be else '<'
        s.n=struct.unpack(s.e+'H',d[0x2e:0x30])[0]; s.toc=struct.unpack(s.e+'I',d[0x30:0x34])[0]
        s.recs=[]; s.seq=0; s.seen=set()
        s.read(s.toc,s.n,False,0)
    def u(s,f,o): return struct.unpack(s.e+f,s.d[o:o+struct.calcsize(f)])[0]
    def read(s,off,n,sub,subtype):
        if off in s.seen or n==0 or off==0: return
        s.seen.add(off)
        p=off
        for i in range(n):
            t=s.d[p+1]; cnt=s.u('H',p+2); o=s.u('I',p+4)
            if sub:
                p+=10
                if cnt and o:
                    s.recs.append((subtype if t!=subtype and subtype else t,o,s.seq,cnt))
                continue
            sty=s.d[p+11]; p+=16
            if t==0 and cnt==0: s.seq+=1
            elif t==1: s.read(o,cnt,True,sty); s.seq+=1
            elif t==0: s.read(o,cnt,False,0)
            else:
                if cnt and o: s.recs.append((t,o,s.seq,cnt))
                s.seq+=1
    def of(s,seq): return [r for r in s.recs if r[2]==seq]
    def ty(s,t): return [r for r in s.recs if r[0]==t]
if __name__=='__main__':
    d=load(sys.argv[1]); pm=PM(d)
    print('endian','BE' if pm.be else 'LE','ver byte 0x2a',hex(d[0x2a]),'word 0x6e',hex(struct.unpack('<H',d[0x6e:0x70])[0]),'ntoc',pm.n)
    for r in pm.recs: print('type %02x off %06x seq %d count %d'%(r[0],r[1],r[2],r[3]))
