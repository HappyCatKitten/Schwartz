"""Score held-out Schwartz views. This is the first evaluation stage that
opens a withheld image or its reference depth. Do not mix it into geometry.
"""
from pathlib import Path
import numpy as np
from PIL import Image
import OpenEXR
from scipy.ndimage import gaussian_filter
import json,sys,math,hashlib,os,shutil

def rgb(p):
    with Image.open(p) as im:return np.asarray(im.convert('RGB'),dtype=np.float32)
def ssim(x,y):
    # Rec.709 luma, normalized SDR samples, Gaussian SSIM, valid 11x11 windows.
    co=np.array([.2126,.7152,.0722],dtype=np.float64)/255
    a=x@co;b=y@co
    def blur(t):return gaussian_filter(t,sigma=1.5,radius=5,mode='reflect')
    ax=blur(a);by=blur(b)
    l=(2*ax*by+.01**2)/(ax**2+by**2+.01**2)
    var_a=blur(a*a)-ax*ax;var_b=blur(b*b)-by*by
    cs=(2*(blur(a*b)-ax*by)+.03**2)/(var_a+var_b+.03**2)
    return float((l*cs)[5:-5,5:-5].mean())
def psnr(d):
    mse=float(np.mean(d**2,dtype=np.float64))
    if mse<=0:raise ValueError('Identical files are not held-out comparisons')
    return -10*math.log10(mse/(255**2))
def score(key):
    spec=json.loads(Path('prepared',key+'.json').read_text())
    folder=spec['folder'];target=spec['target_folder'];i=spec['view']
    if (folder==target and i in spec['source_ids']) or not spec['held_out']:raise ValueError('Invalid test view')
    views=spec.get('source_views',[dict(folder=folder,index=idx) for idx in spec['source_ids']])
    if dict(folder=target,index=i) in views:raise ValueError('Reference may not supply surface inputs')
    shot=Path('shots',key)
    run=json.loads((shot/'run.json').read_text())
    if run['errs']:raise ValueError(run['errs'])
    ref=Path(target,f'{i:04d}.png')
    a=rgb(ref);b=rgb(shot/'color.png');norm=rgb(shot/'normals.png')
    if a.shape!=b.shape or b.shape!=norm.shape:raise ValueError('Resolution mismatch')
    d=a-b
    mask=(np.ptp(norm,axis=2)==0)&(norm[:,:,0]>=51)&(norm[:,:,0]<=54)
    height,width=a.shape[:2]
    stats=dict(label=key,reference=ref.as_posix(),source_views=views,
        size=[width,height],source_count=len(spec['source_ids']),held_out=True,
        triangles=run['outputs']['color']['triangles'],draws=run['outputs']['color']['draws'],
        backend=run['init']['backend'],pixels=int(mask.size),all_pixels_psnr_db=psnr(d),
        all_pixels_mae_8bit=float(np.mean(np.abs(d),dtype=np.float64)),luma_ssim=ssim(a,b),
        all_pixels_within_10_rgb=float(np.mean(np.max(np.abs(d),axis=2)<=10)),
        covered_psnr_db=psnr(d[~mask]),coverage=float(1-mask.mean()),uncovered=int(mask.sum()))
    if (shot/'z.f32').exists():
        # Read the actual engine depth attachment from a separate GPU pass.
        meta=json.loads((shot/'z.json').read_text())
        if [width,height]!=[meta['w'],meta['h']] or meta['camera']!=run['init']['cam']:raise ValueError('Mismatched G-buffer')
        z=np.fromfile(shot/'z.f32',dtype='<f4').reshape((height,width)).astype(float)
        if not (np.isfinite(z).all() and np.nanmin(z)>=0 and np.nanmax(z)<=1.):raise ValueError('Invalid Z')
        if np.count_nonzero(mask!=(z>=.9999999))>int(.0001*mask.size):raise ValueError('Coverage check failed')
        n=meta['near'];f=meta['far']
        out=n*f/(f-z*(f-n))
        base=OpenEXR.File(str(ref.with_suffix('.exr')),separate_channels=True).channels()['R'].pixels.astype(np.float64)*.01
        valid=(base>.15)&np.isfinite(base)
        if width==height:valid &= base<655.03
        keep=valid&~mask
        diff=np.abs(out-base)[keep]
        stats['z_buffer']=dict(reference_valid=int(valid.sum()),valid_and_covered=int(keep.sum()),
            matched_coverage=float(keep.sum()/valid.sum()),
            median_axial_error_m=float(np.median(diff)),p90_axial_error_m=float(np.percentile(diff,90)),
            median_pct=float(np.median(diff/base[keep])*100),
            reference_fraction_within_one_percent=float((diff<.01*base[keep]).sum()/valid.sum()),
            viewport_clear=int(np.count_nonzero(z==1.)))
    if (shot/'timing.json').exists():
        timing=json.loads((shot/'timing.json').read_text())
        stats['median_batch_ms_per_draw']={k:g['median_ms'] for k,g in timing['groups'].items()}
    (shot/'metrics.json').write_text(json.dumps(stats,indent=2,allow_nan=False)+'\n')
    print(key,'PSNR',round(stats['all_pixels_psnr_db'],2),'SSIM',round(stats['luma_ssim'],4),
        'coverage',round(100*stats['coverage'],2),'z',stats.get('z_buffer',{}),flush=True)
    return stats
if __name__=='__main__':
    for key in sys.argv[1:]:score(key)
