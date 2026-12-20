"""Use the Schwartz agent protocol for calibrated research imports."""
import os,sys,asyncio,json,hashlib,subprocess
from pathlib import Path
from mcp import ClientSession,StdioServerParameters
from mcp.client.stdio import stdio_client

engine=Path(os.environ['SCHWARTZ_HOME']).resolve()
work=Path.cwd()
def sha(p):
 with open(p,"rb") as f:return hashlib.file_digest(f,'sha256').hexdigest()
async def main(labels):
 env=dict(os.environ)
 env.pop("SCHWARTZ_MCP_UE",None)
 params=StdioServerParameters(command=sys.executable,args=[str(engine/'schwartz'),'mcp','--project',str(work)],cwd=engine,env=env)
 async with stdio_client(params) as io,ClientSession(*io) as client:
    server=(await client.initialize()).serverInfo
    tools=set(t.name for t in (await client.list_tools()).tools)
    for label in labels:
        target='levels/'+label
        folder=work/target
        model=work/'prepared'/(label+'.glb')
        settings=json.loads(model.with_suffix('.json').read_text())
        audit=work/'prepared'/(label+'.agent.json')
        record=json.loads(audit.read_text()) if audit.is_file() else dict(toolkit=server.name, model=model.name,model_sha256=sha(model),steps=[])
        if record['model_sha256']!=sha(model):raise ValueError('Use a new label for a changed mesh')
        async def call(step, **args):
            name='schwartz_'+step
            if name not in tools:raise ValueError('Tool unavailable '+name)
            args.setdefault('project',target)
            print(label,name,flush=True)
            data=await client.call_tool(name,args)
            if data.isError:raise RuntimeError('MCP '+name+' '+data.content[0].text[:1100])
            obj=data.structuredContent or json.loads(data.content[0].text)
            receipt=dict(tool=name,input=args,result={k:obj[k] for k in ('ok','command','passed','vertices','triangles','texture_size','warnings','bytes','name','mode','package_bytes','stats','size') if k in obj})
            record['steps'].append(receipt)
            audit.write_text(json.dumps(record,indent=2)+'\n')
            return obj
        if not (folder/'schwartz.json').is_file():
            await call('new',project='.',path=target,empty=True,title='MatrixCity research • '+label.title())
        def doc():
            return json.loads((folder/'schwartz.json').read_text())
        for actor in doc()['actors']:
            if actor["name"] in ("floor","start"):await call("remove",name=actor['name'])
        if label not in doc()['assets']:
            obj=await call('import',source='../../prepared/'+label+'.glb',name=label,size=settings['size'][0])
            print('imported',obj.get('triangles'),obj.get('vertices'),str(obj.get('warnings',[]))[:180],flush=True)
        if not doc()['actors']:
            await call('place',name=label,asset=label,at=[0,0,0],body='ghost')
        await call('camera',position=settings['position'],target=settings['target'],fov=settings['fov'])
        # Disable the default terrain and retain the dataset world coordinate system.
        scene=doc()
        scene.update(terrain='void',lighting=dict(fog=0.0,vignette=0.0,azimuth=151.,elevation=34.,
                    power=5.5,ambient=2.1,contrast=1.,saturation=1.,exposure=.35,bloom=0.))
        (folder/'schwartz.json').write_text(json.dumps(scene,indent=2)+'\n')
        await call('list')
        if os.getenv("BUILD_MCP")=="1":
            out=await call('build',web=True)
            print('Built',label,str(out.get('bytes')),flush=True)
        from tools.agent.packager import cook
        temp=work/'cooked'/label
        temp.mkdir(exist_ok=True,parents=True)
        cook(folder,doc(),temp)
        record.update(level_sha256=sha(temp/'stage.scw'),level_bytes=(temp/'stage.scw').stat().st_size)
        print('SCWORLD',record['level_bytes'],record['level_sha256'],flush=True)
        audit.write_text(json.dumps(record,indent=2)+'\n')

if __name__=='__main__':
 try:asyncio.run(main(sys.argv[1:]))
 except Exception as ex:
    while isinstance(ex,BaseExceptionGroup):ex=ex.exceptions[0]
    print('ERROR',repr(ex),flush=True)
    raise
