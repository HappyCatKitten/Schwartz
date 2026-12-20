# MatrixCity view study data

This branch holds measured views and derived assets for a noncommercial reproducibility study in the [Schwartz browser gallery](https://happycatkitten.github.io/Schwartz/city-sample/). The engine and the study code are on [main](https://github.com/HappyCatKitten/Schwartz/tree/main/examples/city-study).

**Attribution** — Yixuan Li, Lihan Jiang, Linning Xu, Yuanbo Xiangli, Zhenzhi Wang, Dahua Lin and Bo Dai. [MatrixCity, ICCV 2023](https://city-super.github.io/matrixcity/). [Pinned dataset](https://huggingface.co/datasets/BoDai/MatrixCity/tree/22237509a7a16d5c0136b58b39597629a63b338d). City Sample environment by Epic Games. No affiliation or endorsement.

The [authors’ licence](https://city-super.github.io/matrixcity/) for the measurements is [Creative Commons Attribution–NonCommercial 4.0 International](https://creativecommons.org/licenses/by-nc/4.0/). The adapted data on this branch is provided under the [same terms](https://creativecommons.org/licenses/by-nc/4.0/). **For noncommercial use only.** Other rights in the original environment remain with their holders. No Unreal Engine source, original game packages, characters, or game logic are included.

We unprojected neighbouring RGB and depth measurements, filtered their triangles, calibrated the street sky, converted the surfaces into Schwartz scenes and rendered three additional views and diagnostic passes. Each Unreal.png is an unmodified held-out reference frame. Dataset.json lists source identifiers, ranges and SHA-256 digests.

Each compressed scene is a Schwartz world with matching WebP material maps. Camera, import and result records are JSON. The primary comparison uses captured colours. The result cannot establish equivalence between game engines.
