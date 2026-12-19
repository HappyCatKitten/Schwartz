"""CC0 Smuggler's Cove material slots, authored UE names, public source IDs."""

GROUND = [
    ('coast','ocean_floor_01',22),
    ('sand','coast_sand_03',20),
    ('cliff','coastal_cliff_05',21),
    ('ocean','coast_sand_02',30),
    ('grass','coast_sand_rocks_02',40),
]

# Each record names the source diffuse stem, material object, public Poly
# Haven asset key and optional sub-material. None selects direct UE exports.
ASSETS = [
    ('dutch_ship_large_01_hull','MI_dutch_ship_hull','dutch_ship_large_01','hull'),
    ('dutch_ship_large_01_rigging','MI_dutch_ship_rigging','dutch_ship_large_01','rigging'),
    *((f'ship_pinnace_{k}',f'MI_ship_pinnace_{k}','ship_pinnace',k)
      for k in ('aft','deck','details','hull','interior','rigging','sails')),
    ('boat_dutch_small','M_boat_dutch_small_02',None,''),
    ('fort_trim','MI_fort_01_trim','modular_fort_01','trim'),
    ('fort_wall','MI_fort_01_wall','modular_fort_01','wall'),
    ('wooden_pier_planks','MI_wooden_pier_planks','modular_wooden_pier','planks'),
    ('wooden_pier_poles','MI_wooden_pier_poles','modular_wooden_pier','poles'),
    ('cannon_01','MI_cannon_01','cannon_01',''),
    ('wooden_barrels_01_a','MI_wooden_barrels_01_a','wooden_barrels_01','barrel01'),
    ('wooden_barrels_01_pieces','MI_wooden_barrels_01_pieces','wooden_barrels_01','pieces'),
    ('wooden_crate_01','MI_wooden_crate_01','wooden_crate_01',''),
    ('wooden_crate_02','MI_wooden_crate_02','wooden_crate_02',''),
    ('calathea_orbifolia_01','MI_calathea_orbifolia_01','calathea_orbifolia_01',''),
    ('pachira_aquatica_01_leaves','MI_pachira_aquatica_01_leaves','pachira_aquatica_01','leaves'),
    ('pachira_aquatica_01_bark','MI_pachira_aquatica_bark','pachira_aquatica_01','bark'),
    *((f'island_tree_0{n}_bark',f'M_island_tree_0{n}_bark',None,'')
      for n in (1,2,3)),
    ('island_tree_branches','M_island_tree_branches',None,''),
    ('island_tree_leaves','M_island_tree_leaves',None,''),
    ('coast_land_rocks_02','MI_coast_land_rocks_02',None,''),
    ('coast_land_rocks_01_d','MI_coast_rocks_01',None,''),
    ('coast_rocks_02','MI_coast_rocks_02',None,''),
    ('coast_rocks_03','MI_coast_rocks_03',None,''),
    ('coast_rocks_04','MI_coast_rocks_04',None,''),
    ('coastal_cliff_02','MI_coastal_cliff_02',None,''),
    ('coastal_cliff_04','MI_coastal_cliff_04',None,''),
    ('sand_rocks_small_01','MI_sand_rocks_small_01',None,''),
    *((f'coast_land_rocks_01_{q}',f'M_coast_land_rocks_01_{q}',None,'') for q in 'abc'),
    ('coastal_cliff_03','M_coastal_cliff_03',None,''),
    ('coastal_cliff_05','M_coastal_cliff_05',None,''),
    ('sand_rocks_small_03','M_sand_rocks_small_03',None,''),
    ('sand_rocks_small_04','M_sand_rocks_small_04',None,''),
]
SLOTS = [(name,'M_terrain_master',name if name.startswith('coast_sand_') else None,'')
         for field,name,tiling in GROUND] + ASSETS
CUTOUT = {'ship_pinnace_sails','island_tree_leaves','pachira_aquatica_01_leaves','calathea_orbifolia_01'}
SUBSURFACE = {
    'pachira_aquatica_01_leaves': ([0.238927,0.375,0.007812],0.12),
    'calathea_orbifolia_01': ([0.282067,0.442708,0.009223],0.256),
    'island_tree_leaves': (None,0.5),
}
SPECULAR = {
    'cannon_01':0.176, 'ship_pinnace_sails':0.044,
    'island_tree_01_bark':0, 'island_tree_02_bark':0,'island_tree_03_bark':0,
    'island_tree_branches':0, 'island_tree_leaves':0.01,
    'pachira_aquatica_01_leaves':0.414246,'pachira_aquatica_01_bark':0.036,
    'calathea_orbifolia_01':0.26,
    'coastal_cliff_05':0.1,'sand_rocks_small_04':0.1,
    **{f'coast_land_rocks_01_{q}':0.1 for q in 'abc'},
}


def make_index(size):
    layers = []
    materials = {}
    for i,(name,material,asset,part) in enumerate(SLOTS):
        ground = i < 5
        ship = name.startswith(('dutch_ship_','ship_pinnace_'))
        period = GROUND[i][2] if ground else 1.0
        layer = dict(index=i,name=name,material=material,
                     a=f'a{i}.webp',b=f'b{i}.webp',c=f'c{i}.webp',
                     hasMask=False, hasEmission=False, emissionGain=0.0,
                     hasCutout=name in CUTOUT, twoSided=ship or name in SUBSURFACE or name=='pachira_aquatica_01_bark',
                     alphaCutoff=0.3333 if name in CUTOUT else 0.0, uvScale=[1.0/period]*2,
                     specular=0.1 if ground else SPECULAR.get(name,0.3 if ship else 0.5),
                     hasSubsurface=name in SUBSURFACE)
        if ground:
            layer.update(field=GROUND[i][0], repeatsPerMeter=1.0/period)
        else:
            materials[material]=i
        layers.append(layer)
    return dict(version=1, source="Poly Haven • Smuggler's Cove (CC0)",
                origin='top-left', normalConvention='DirectX', alphaMin=1,
                sizes={'a':size, 'b':size, 'c':size},
                channels={'a':['baseR_srgb', 'baseG_srgb', 'baseB_srgb', 'occlusion'],
                          'b':['normalX_dx', 'normalY_dx', 'roughness', 'metallic'],
                          'c':['subsurfaceR', 'subsurfaceG', 'subsurfaceB', 'opacity']},
                layers=layers,materials=materials,
                water={'material':'M_ocean_water_Inst', 'scaleMeters':[30,500],
                       'speedUVPerSecond':[[0.007,0.015],[-0.007,-0.015]],
                       'secondaryFrequency':1.2,'fadeStartMeters':50,'fadeLengthMeters':250,
                       'normalStrength':0.04,'scatteringColor':[0.1472142,0.4621633,0.7239583],
                       'scatteringPerMeter':0.0014,'absorptionColor':[0.048349,0.4073063,0.4791667],
                       'absorptionPerMeter':0.6587253},

                landscape=dict(layers=list(range(5)),fields=[f[0] for f in GROUND],
                               gridMeters=1.0, originUEMeters=[-508,-508]))
