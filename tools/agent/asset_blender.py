"""Executed only inside Blender (4.5+). Export visible surfaces at the current pose."""

from pathlib import Path
import sys

import bpy


source, output = (Path(s) for s in sys.argv[sys.argv.index("--") + 1 :])
if source.suffix.lower() == ".blend":
    bpy.ops.wm.open_mainfile(filepath=str(source), load_ui=False, use_scripts=False)
else:
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.fbx(filepath=str(source), use_image_search=False, use_anim=False)

# Do not quietly bake unrelated images from external paths into a game.
if bpy.data.libraries:
    raise ValueError("Make linked Blender libraries local before exporting")
for image in bpy.data.images:
    if image.source == "FILE" and image.filepath and not image.packed_file:
        path = Path(bpy.path.abspath(image.filepath)).resolve()
        if not path.is_relative_to(source.parent) or not path.is_file():
            raise ValueError(f"Pack or relink external image {image.name} before importing")

result = bpy.ops.export_scene.gltf(
    filepath=str(output),
    export_format="GLB",
    export_yup=True,
    use_visible=True,
    export_animations=False,
    export_apply=True,
    export_materials="EXPORT",
    export_skins=False,
    export_cameras=False,
    export_lights=False,
)
if "FINISHED" not in result:
    raise RuntimeError(f"Blender export failed: {result}")
