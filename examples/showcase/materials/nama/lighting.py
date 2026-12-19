"""Integrate equirectangular sky radiance into diffuse SH9 and a separate solar term."""
import json
import cv2
import numpy as np
from discover import ROOT

# Real SH with Y up, normalized Lambertian convolution coefficients 1, 2/3,
# and 1/4. The factors include the basis normalization twice, so shaders
# evaluate the simple polynomial directly, with no second division by pi.
FACTORS = np.array([1/4, 1/2, 1/2, 1/2, 15/16, 15/16, 5/64, 15/16, 15/64]) / np.pi
TERMS = ['1','x','y','z','x*y','y*z','3*y*y-1','z*x','x*x-z*z']


def basis(d):
    x,y,z = np.moveaxis(d,-1,0)
    return np.stack((np.ones_like(x),x,y,z,x*y,y*z,3*y*y-1,z*x,x*x-z*z),axis=-1)


def samples(width,height,block=64):
    yaw = ((np.arange(width)+0.5) / width - 0.5) * 2 * np.pi
    row_bound = np.arange(height+1)/height * np.pi
    span = (np.cos(row_bound[:-1])-np.cos(row_bound[1:])) * 2*np.pi / width
    col = ((np.arange(height)+0.5)/height*np.pi)[:,None]
    for i in range(0,height,block):
        rows = slice(i,i+block)
        h = np.sin(col[rows])
        x = h * np.cos(yaw)
        y = np.broadcast_to(np.cos(col[rows]),x.shape)
        z = h * np.sin(yaw)
        yield rows, np.stack((x,y,z),axis=-1), span[rows,None,None]


def analyze(directory=ROOT):
    sky = json.loads((directory/'sky.json').read_text())
    pixels = cv2.imread(str(directory/sky['file']),cv2.IMREAD_UNCHANGED)[:,:,::-1]
    h,w,_ = pixels.shape
    direction = np.array(sky['sun']['directionYUp'])
    radius = 0.60
    # Replace just the disk and its immediate optical bloom by the adjacent
    # sky. The larger sun glow remains in the diffuse environment.
    cutoff, band = np.cos(np.radians([radius,0.85]))
    annulus = []
    for rows, rays, omega in samples(w,h):
        dot = rays@direction
        if dot.max() >= band:
            ring = (dot>=band)&(dot<cutoff)
            annulus.append(pixels[rows][ring])
    fill = np.median(np.concatenate(annulus),axis=0).astype(np.float64)
    all_light = np.zeros((9,3))
    solar = np.zeros((9,3))
    constant = np.zeros(9)
    over_sun = 0.0
    axes = np.vstack((np.eye(3),-np.eye(3),direction,-direction))
    reference = np.zeros((len(axes),3))
    for rows, rays, omega in samples(w,h):
        dots = rays@direction
        idx = dots >= cutoff
        area_light = pixels[rows]*omega
        all_basis = basis(rays).reshape(-1,9)
        all_light += all_basis.T @ area_light.reshape(-1,3)
        constant += all_basis.T @ np.broadcast_to(omega[:,:,0],dots.shape).ravel()
        if idx.any():
            removed = (pixels[rows][idx]-fill)*np.broadcast_to(omega[:,:,0],dots.shape)[idx,None]
            solar += basis(rays[idx]).T@removed
            area_light[idx] -= removed
            over_sun += np.broadcast_to(omega[:,:,0],dots.shape)[idx].sum()
        reference += np.maximum(rays.reshape(-1,3)@axes.T,0).T@area_light.reshape(-1,3)/np.pi

    if not np.allclose(constant*FACTORS,[1.0]+[0]*8,atol=2e-7):
        raise ValueError(f'Normalization check failed {constant*FACTORS}')
    full = all_light * FACTORS[:,None]
    if not np.allclose(full[0],sky['meanRGB'],rtol=0.0001):
        raise ValueError('HDR mean disagrees with direct integration')
    ambient = (all_light-solar)*FACTORS[:,None]
    predicted = basis(axes)@ambient
    total_error = np.abs(predicted-reference)
    out = {
        'file':sky['file'], 'units':'Raw linear HDR, Lambertian irradiance divided by pi',
        'axes':'Y up. u=.5 points along +X, u=.75 points along +Z. Apply the same sky-space transform to the normal as to the sky lookup.',
        'basis':TERMS, 'full':full.tolist(), 'ambient':ambient.tolist(),
        'sun':{'direction':direction.tolist(), 'separationRadiusDegrees':radius,
               'angularAreaSr':over_sun, 'fillRadiance':fill.tolist(),
               'irradiance':solar[0].tolist(), 'overPi':(solar[0]/np.pi).tolist()},
        'validation': {'axes':axes.tolist(),'ambientIntegrated':reference.tolist(),
                       'ambientEstimated':predicted.tolist(), 'meanAbsError':float(total_error.mean()),
                       'maxAbsError':float(total_error.max())}
    }
    (directory/'lighting.json').write_text(json.dumps(out,indent=2)+'\n')
    print('Mean diffuse',ambient[0], 'Direct / pi',solar[0]/np.pi)
    print('Normalized SH9 ambient validation MAE',total_error.mean(),'max',total_error.max())


if __name__ == '__main__':
    analyze()
