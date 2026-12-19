# Sources and dependency notices

[Lower Sector by Michael Altuna](https://michaelaltuna.com/lowersector) is a [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) modular environment. The bake reads the extracted level, geometry and textures. The procedural ground box and generic cubes are constructed from their mathematical bounds. The additional creative lamps are listed in `lights.json`.

## Build dependencies

Install these separately. The recipe contains source code and references. No dependency binaries, renderer headers, Unreal Engine code or original scene packages are bundled with it.

| Dependency | Upstream license |
| --- | --- |
| [Embree 4](https://github.com/RenderKit/embree/blob/master/LICENSE.txt) | Apache License 2.0 |
| [NumPy](https://numpy.org/doc/stable/license.html) | BSD 3-Clause |
| [Pillow](https://pillow.readthedocs.io/en/stable/about.html) | MIT-CMU |

The helper also requires Python and a C++ compiler with its OpenMP runtime. The build uses the host toolchain. See the upstream notices that accompany those installations. The asset and dependency terms above describe their respective projects.
