# City Sample view study

**[Open the gallery](https://happycatkitten.github.io/Schwartz/city-sample/)** · [Elevated freeway](https://happycatkitten.github.io/Schwartz/city-sample/Study/Elevated/) · [Towers](https://happycatkitten.github.io/Schwartz/city-sample/Study/Towers/) · [Wet avenue](https://happycatkitten.github.io/Schwartz/city-sample/Study/Avenue/)

The comparison shows three static 3D reconstructions of Big City rendered in Schwartz. The original City Sample project, playable traffic, behaviour, World Partition content and Blueprints are absent. The viewer fetches only the requested scene and runs in the browser. Drag to move the camera, right-drag to look around, press **R** to return to the comparison, or switch to normals or depth. The experimental relighting pass works on textures that already contain light.

## Measurements

| Camera | Input views | Rendered triangles | Coverage | SSIM | RGB PSNR |
| --- | ---: | ---: | ---: | ---: | ---: |
| Elevated freeway | 6 | 592,784 | 99.31% | 0.899 | 28.21 dB |
| Towers | 6 | 629,724 | 99.11% | 0.869 | 27.20 dB |
| Wet avenue | 8 | 352,831 | 98.65% | 0.859 | 24.07 dB |

The input camera poses and optical depth are unprojected into textured triangles in metres. Supplementary aerial geometry fills gaps visible in the first two-camera Schwartz depth pass. Street measurements with saturated depth use a distant shell. Two material gains align the upward camera with its neighbour. The Schwartz agent imports each mesh into an empty level, places it and sets the camera. The [pinned runtime](https://github.com/HappyCatKitten/Schwartz/tree/36c9e62ea7f6be1c02de1fdd15074b494e21c1e5) renders the result using its colour diagnostic at native resolution on an AMD RDNA 2 adapter.

The target image and depth map stay out of the player. The evaluation uses the original PNGs, including visible gaps. Coverage counts all nonempty pixels, including the sky shell. SSIM uses Rec. 709 luma and valid Gaussian windows with a standard deviation of 1.5 pixels. RGB PSNR uses the mean of squared differences across all channels. These are development views used to assess successive revisions. Their scores measure view reconstruction and cannot establish performance or rendering parity with Unreal Engine.

## Files and credits

The [data branch](https://github.com/HappyCatKitten/Schwartz/tree/72345a5316e2f6e634693dcdfd9f255569b85205) contains the three compressed Schwartz worlds, texture maps, camera definitions, reference PNGs, measured results and MCP import logs. [Dataset.json](https://github.com/HappyCatKitten/Schwartz/blob/72345a5316e2f6e634693dcdfd9f255569b85205/Dataset.json) identifies the source measurements. The [published site](https://github.com/HappyCatKitten/Schwartz/tree/gh-pages/city-sample) uses compact WebP previews and validates the data files against their SHA-256 hashes before rendering.

**Noncommercial research only.** Adapted from [MatrixCity](https://city-super.github.io/matrixcity/), by Yixuan Li, Lihan Jiang, Linning Xu, Yuanbo Xiangli, Zhenzhi Wang, Dahua Lin and Bo Dai (ICCV 2023), under [CC BY-NC 4.0](https://creativecommons.org/licenses/by-nc/4.0/). The data and derived views retain those terms. City Sample environment by Epic Games. No affiliation or endorsement.
