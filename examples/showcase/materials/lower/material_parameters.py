"""Linear coefficients from the artist's material graphs and instance overrides."""

# Unlisted materials have no emissive input. RollDoor uses just R, replicated
# into RGB in its original grayscale emissive map. M_Pipes1 references a
# RollDoor emitter in a disconnected expression, so its real output is zero.
EMISSION = {
    "M_Bottington": 0.1,
    "M_BuildingPaneling01": 1.0,
    "M_CablePower": 0.1,
    "M_Entrance01": 1.0,
    "M_EntranceTop01": 1.0,
    "M_Entrance02": 1.0,
    "M_PowerBox": 0.2,
    "M_PowerCar": 0.5,
    "M_RollDoor01": 0.2,
    "M_RoofTop": 0.25,
    "M_Skybridge": 0.25,
    "M_SkyTower": 1.0,
}

PAINT = {
    "MI_Tower8x_Inst": [0.457929, 0.71875, 0.145426],
    "MI_Tower8x_Inst1": [0.138127, 0.140625, 0.129962],
    "MI_Tower8x_Inst2": [0.953125, 0.54818, 0.0],
    "MI_Tower8x_Inst3": [0.916667, 0.101448, 0.285524],
    "MI_Wall6x_Inst": [0.046925, 0.432955, 0.604167],
    "MI_Wall6x_Inst1": [0.885417, 0.853973, 0.056364],
    "MI_Wall6x_Inst2": [0.212972, 0.213542, 0.203594],
}


def _surface(color, gain=0.0, metallic=0.0, roughness=0.5, opacity=1.0, **extra):
    return dict(color=color, metallic=metallic, roughness=roughness, opacity=opacity,
                emissionGain=gain, **extra)


SPECIAL = {
    "Glass": _surface([0.103382, 0.269869, 0.317708], metallic=1.0, roughness=0.22,
                      opacity=0.6, fresnelIor=[1.0, 1.52]),
    "FlickerlIght": _surface([0.854167, 0.0, 0.0], 0.25, sineHz=1.0),
    "Emiss_blue": _surface([0.141639, 0.664807, 0.854167], 0.1),
    "NewMaterial4": _surface([0.146537, 0.694463, 0.916667], 0.2),
    # UE 5.9 migrates BGRA 0a 19 95 ff to this linear inline BaseColor.
    "M_Hose_temp": _surface([0.584314, 0.098039, 0.039216]),
}

DECAL_NAMES = (
    "CC0", "CC01", "Decal_Face02", "Decal_Face03", "Decal_Num_01",
    "Decal_Num_02", "Decal_Num_03", "Decal_PaintLine01", "Decal_RedLine",
    "Decal_Skellyface", "Decal_WallGraphic01", "Ground_Decal01",
)


def _decal(layer, tint=(1, 1, 1), emission=(0, 0, 0), roughness=0.5, red=False):
    return dict(layer=layer, tint=list(tint), emission=list(emission),
                roughness=roughness, roughnessFromRed=red)


_NUM = (0.36134, 0.369792, 0.338027)
_CC0 = (0.00216254, 0.00940253, 0.01)
DECALS = {
    "Decal_CC0": _decal(0, emission=_CC0),
    "Decal_CC0_Horiz": _decal(1, emission=_CC0),
    "DecalFace": _decal(2),
    "DecalFace1": _decal(2, emission=[0.05] * 3),
    "DecalFace03": _decal(3),
    "Decal_Num01": _decal(4, _NUM),
    "Decal_Num02": _decal(5, _NUM),
    "Decal_Num03": _decal(6, _NUM),
    "Decal_Paintline_red": _decal(7, [0.505208, 0.031575, 0.031575], roughness=0.4),
    "Decal_Paintline_white_Inst": _decal(7, [0.505208, 0.486789, 0.486789], roughness=0.4),
    "Decal_Paintline01_Red": _decal(8, roughness=0.4),
    "Decal_Skelly": _decal(9),
    "Decal_Skelly_Emis": _decal(9, emission=[0.025] * 3),
    "Decal_WallGraphic1": _decal(10, red=True),
    "M_Decal_Ground01": _decal(11),
}
