# usd_layer.py make DIR: a layer with every kind of value (tests/data/k.usda, .usdc and other.usda), written by OpenUSD. usd_layer.py cmp DIR: compares what
# examples/usdcat.rs wrote as k_tt.usda, k_tc.usdc (from the text), k_ct.usda, k_cc.usdc (from the binary) with it.
import sys,os
from pxr import Sdf,Gf,Vt,Usd
d=sys.argv[-1]
if sys.argv[-2]=='make':
    st=Usd.Stage.CreateNew(d+'/k.usda'); r=st.DefinePrim('/A','Xform'); st.SetDefaultPrim(r); st.SetMetadata('comment','hello "x"\nline'); st.SetStartTimeCode(1); st.SetEndTimeCode(9.5)
    T=Sdf.ValueTypeNames; import random; random.seed(1); F=lambda:random.uniform(-9,9)
    def put(n,t,v): a=r.CreateAttribute(n,t); a.Set(v)
    for n,t,v in [('b',T.Bool,True),('uc',T.UChar,200),('i',T.Int,-5),('ib',T.Int,2000000000),('ui',T.UInt,4000000000),('i64',T.Int64,-2**40),('i64s',T.Int64,-3),('u64',T.UInt64,2**50),('h',T.Half,.3),('f',T.Float,.1),('d',T.Double,.1),('d2',T.Double,2.5),('s',T.String,'a"b\\c\n\u00e5'),('t',T.Token,'tok'),('as',T.Asset,'./x/y.png'),('tc',T.TimeCode,3.5),
        ('m2',T.Matrix2d,Gf.Matrix2d(1,2,3,4)),('m3',T.Matrix3d,Gf.Matrix3d(1)),('m4',T.Matrix4d,Gf.Matrix4d(*range(16))),('m4i',T.Matrix4d,Gf.Matrix4d(1)),('qd',T.Quatd,Gf.Quatd(1,2,3,4)),('qf',T.Quatf,Gf.Quatf(1,2,3,4.5)),('qh',T.Quath,Gf.Quath(1,2,3,4)),
        ('v2f',T.Float2,Gf.Vec2f(1,2)),('v2fx',T.Float2,Gf.Vec2f(1.5,2)),('v3d',T.Double3,Gf.Vec3d(1,2,3.5)),('v3i',T.Int3,Gf.Vec3i(1,2,300)),('v4h',T.Half4,Gf.Vec4h(1,2,3,4)),('p',T.Point3f,Gf.Vec3f(1,2,3)),('c',T.Color3f,Gf.Vec3f(.1,.2,.3)),('n',T.Normal3f,Gf.Vec3f(0,0,1)),('tx',T.TexCoord2f,Gf.Vec2f(0,1))]: put(n,t,v)
    n=100
    for nm,t,v in [('ab',T.BoolArray,[i%3==0 for i in range(n)]),('auc',T.UCharArray,[i for i in range(n)]),('ai',T.IntArray,[i*i for i in range(n)]),('aibig',T.IntArray,[random.randrange(-2**31,2**31) for i in range(n)]),('aui',T.UIntArray,[4000000000+i for i in range(n)]),('ai64',T.Int64Array,[i*2**35 for i in range(n)]),('au64',T.UInt64Array,[i for i in range(n)]),
        ('ah',T.HalfArray,[F() for i in range(n)]),('af',T.FloatArray,[F() for i in range(n)]),('afi',T.FloatArray,[float(i) for i in range(n)]),('aft',T.FloatArray,[random.choice([.1,.2,.3]) for i in range(n*4)]),('ad',T.DoubleArray,[F() for i in range(n)]),('as2',T.StringArray,['a','b','a']),('at',T.TokenArray,['x','y']),('aas',T.AssetArray,['a.png','b/c.png']),
        ('ap',T.Point3fArray,[(F(),F(),F()) for i in range(n)]),('a2',T.Float2Array,[(F(),F()) for i in range(3)]),('a2i',T.Int2Array,Vt.Vec2iArray([Gf.Vec2i(i,-i) for i in range(n)])),('aqf',T.QuatfArray,[Gf.Quatf(F(),F(),F(),F()) for i in range(3)]),('aqh',T.QuathArray,[Gf.Quath(1,2,3,4)]),('am',T.Matrix4dArray,[Gf.Matrix4d(*[F() for _ in range(16)]) for i in range(2)]),('ae',T.FloatArray,[]),('a3d',T.Double3Array,[(F(),F(),F())]*3)]: put(nm,t,v)
    a=r.CreateAttribute('anim',T.Float); [a.Set(i*.5,i) for i in range(20)]; a=r.CreateAttribute('animp',T.Point3fArray); [a.Set([(i,0,0)]*3,i+.5) for i in range(4)]; a.SetMetadata('interpolation','vertex') if 0 else None
    a=r.CreateAttribute('bl',T.Float); a.Set(1.0,1); a.Set(Sdf.ValueBlock(),2); a=r.CreateAttribute('blk',T.Float); a.Block()
    b=st.DefinePrim('/A/B','Mesh'); b.SetMetadata('kind','component'); b.SetCustomDataByKey('x:y',3); b.SetCustomDataByKey('q',Vt.DoubleArray([1.5,2.5])); b.SetInstanceable(True); b.SetActive(False)
    b.CreateRelationship('rr').SetTargets(['/A','/A.f']); a=b.CreateAttribute('con',T.Float,custom=False,variability=Sdf.VariabilityUniform); a.AddConnection('/A.f'); b.ApplyAPI('SkelBindingAPI')
    c=st.CreateClassPrim('/Cl'); c.CreateAttribute('z',T.Int).Set(4); b.GetInherits().AddInherit('/Cl'); e=st.OverridePrim('/A/E'); e.GetReferences().AddReference('./other.usda','/P',Sdf.LayerOffset(2,.5)); e.GetReferences().AddInternalReference('/Cl'); e.GetPayloads().AddPayload('./other.usda')
    v=st.DefinePrim('/V','Xform').GetVariantSets().AddVariantSet('look');
    for x in ('red','blue'):
        v.AddVariant(x); v.SetVariantSelection(x)
        with v.GetVariantEditContext(): st.GetPrimAtPath('/V').CreateAttribute('col',T.String).Set(x); st.DefinePrim('/V/K'+x,'Sphere').CreateAttribute('radius',T.Double).Set(2)
    o=Usd.Stage.CreateNew(d+'/other.usda'); p=o.DefinePrim('/P','Cube'); o.SetDefaultPrim(p); p.CreateAttribute('size',T.Double).Set(3); a=p.CreateAttribute('an',T.Double); a.Set(1,0); a.Set(2,4); q=o.DefinePrim('/P/In','Sphere'); q.CreateRelationship('to').AddTarget('/P'); o.Save()
    st.Save(); st.GetRootLayer().Export(d+'/k.usdc'); sys.exit()
want=Sdf.Layer.FindOrOpen(d+'/k.usda').ExportToString(); ok=True
for f in ('k_tt.usda','k_tc.usdc','k_ct.usda','k_cc.usdc'):
    l=Sdf.Layer.FindOrOpen(d+'/'+f)
    if l is None: print('EV',f,'NOT OPENED'); ok=False; continue
    got=l.ExportToString(); same=got==want; print('EV',f,'same' if same else 'DIFFERS')
    if not same:
        a,b=want.split('\n'),got.split('\n'); print('EV',len(a),len(b)); print('\n'.join('EV - %s\nEV + %s'%(x[:200],y[:200]) for x,y in list(zip(a,b)) if x!=y)[:3000])
print('EV',Usd.Stage.Open(d+'/k_cc.usdc') is not None)
