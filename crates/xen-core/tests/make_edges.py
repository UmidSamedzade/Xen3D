'''Edge lists as Blender builds them. blender -b --factory-startup -t 16 --python make_edges.py -- edges.json   (under 8 threads Blender orders big meshes differently)'''
import bpy, sys, json, random
R=random.Random(5); out=[]; T=sys.argv[sys.argv.index('--')+1]
def grid(n,m): return [(x,y,0) for y in range(m+1) for x in range(n+1)], [[y*(n+1)+x,y*(n+1)+x+1,(y+1)*(n+1)+x+1,(y+1)*(n+1)+x] for y in range(m) for x in range(n)]
def go(name,V,E,F,**k):
    me=bpy.data.meshes.new('m'); me.from_pydata(V,E,F); me.update(**k); out.append(dict(name=name,nv=len(V),given=[list(e) for e in E],faces=F,edges=[list(e.vertices) for e in me.edges]))
for n,m in((5,4),(37,27),(40,25)):
    V,F=grid(n,m); perm=list(range(len(V))); R.shuffle(perm); F=[[perm[i] for i in f] for f in F]; R.shuffle(F); F=[f[(k:=R.randrange(4)):]+f[:k] for f in F]; N=len(V)
    go(f'plain {len(F)}',V,[],F)
    have=[list(p) if R.random()<.5 else [p[1],p[0]] for p in {tuple(sorted((f[i],f[(i+1)%4]))) for f in F for i in range(4)}]; have.sort(); R.shuffle(have); loose=[]
    while len(loose)<9:
        a,b=R.sample(range(N),2); loose.append([a,b])
    some=have[:len(have)//3]+loose; R.shuffle(some)
    go(f'mixed {len(F)}',V,some,F,calc_edges=True); go(f'loose only {len(F)}',V,loose,F,calc_edges=True); go(f'dup {len(F)}',V,loose+[loose[0],loose[1][::-1]],F,calc_edges=True)
json.dump(out,open(T,'w'),separators=(',',':'))
