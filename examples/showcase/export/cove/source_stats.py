from pathlib import Path
import json,re,collections
s=json.load(open('lab/layout.json'))
count=collections.Counter(a['mesh'] for a in s['actors'] if a.get('mesh'))
for b in s['instances']:count[b['mesh']]+=b['count']
stats={}
for key,rec in s['meshes'].items():
 if not key.startswith('/Game/'):continue
 path=Path('ue/Content')/(key[6:]+'.uasset')
 with path.open('rb') as f:raw=f.read(512*1024)
 pairs={k.decode():int(v) for k,v in re.findall(rb'(Triangles|Vertices|NaniteTriangles|NaniteVertices|LODs|Materials)\x00....([0-9]+)\x00',raw,re.S)}
 pairs['instances']=count[key];pairs['bytes']=path.stat().st_size
 stats[key]=pairs
for cat in ['foliage','ships','terrain','props','structures']:
 group={k:v for k,v in stats.items() if '/'+cat+'/' in k}
 print(cat,len(group),sum(v['instances'] for v in group.values()),sum(v['NaniteTriangles'] or v['Triangles'] for v in group.values()),sum((v['NaniteTriangles'] or v['Triangles'])*v['instances'] for v in group.values()),sum(v['Triangles']*v['instances'] for v in group.values()))
for k,v in sorted(stats.items(),key=lambda i:i[1]['bytes']):
 if '/terrain/' in k:print(k.split('/')[-1],v['Triangles'],v['NaniteTriangles'],v['instances'])
Path('lab/source_stats.json').write_text(json.dumps(stats,indent=2))
