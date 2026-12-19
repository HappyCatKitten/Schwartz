"""Generate one denser fallback from a source scan in memory. Never save a UE package."""
import json
import os
from pathlib import Path
import traceback
import unreal as u

w = Path(os.environ['W'])
lab = w / 'lab'

def run():
    name = os.environ['COVE_NEAR_MESH']
    target = json.loads((w/'near-targets.json').read_text())[name]
    key = '/Game/Smugglers_cove/meshes/terrain/' + name
    scene = json.loads((lab/'scene.json').read_text())
    row = scene['meshes'][key]
    assert row['name'] == name and len(row['slots']) == 1
    mesh = u.EditorAssetLibrary.load_asset(key)
    if not mesh:
        raise RuntimeError('Missing source mesh ' + key)
    editor = u.get_default_object(u.StaticMeshEditorSubsystem)
    settings = editor.get_nanite_settings(mesh)
    settings.fallback_target = u.NaniteFallbackTarget.PERCENT_TRIANGLES
    settings.fallback_percent_triangles = min(1.0, target / row['nanite_triangles'])
    settings.fallback_relative_error = 0.0
    print('NEAR_BEGIN', name, target, row['nanite_triangles'])
    mesh.set_editor_property('nanite_settings', settings)
    triangles = mesh.get_num_triangles(0)
    print('NEAR_TRIS', name, triangles)
    if triangles < target * .94 or triangles > target * 1.06:
        raise RuntimeError('Unexpected fallback triangle count')
    opts = u.GLTFExportOptions()
    opts.bake_material_inputs = u.GLTFMaterialBakeMode.DISABLED
    opts.texture_image_format = u.GLTFTextureImageFormat.NONE
    opts.export_vertex_colors = True
    opts.use_mesh_quantization = False
    opts.default_level_of_detail = 0
    path = w/'qa'/(name + '.glb')
    u.GLTFExporter.export_to_gltf(mesh, str(path), opts, set())
    if not path.is_file() or path.stat().st_size < 100:
        raise RuntimeError('Failed GLB export for ' + key)
    print('NEAR_READY', name, triangles, path.stat().st_size)

try:
    run()
except Exception:
    (w/'qa'/'NearError.txt').write_text(traceback.format_exc())
    raise
