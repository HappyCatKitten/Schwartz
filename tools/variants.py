"""Conservative material reachability for an explicitly fixed SCWORLD player."""
from .materials import compile_graph


class MaterialUse:
    """Track only small sets. Mesh slots and layer indices use the on-disk ABI."""

    def __init__(self):
        self.slots = {}
        self.styles = set()
        self.layers = set()
        self.declared = []
        self.kept = []

    def actor(self, row):
        kind = int(row[1])
        layer = min(6, int(row[18]))  # Actor::decode truncates toward zero.
        if kind >= 100:
            layers = self.slots.setdefault(kind - 100, set())
        else:
            if kind in (15, 16):  # light and spawn
                return
            layers = self.layers
            # Detailed prefabs may use positive paint or steel styles.
            if kind >= 9:
                layers.add(3)
        if layer >= 0:
            layers.add(layer)

    def vertex(self, slot, style):
        if slot not in self.slots:
            return
        if style in (0, 8, 9):
            self.layers.update(self.slots[slot])
        elif 16 <= style <= 31 and style.is_integer():
            self.styles.add(int(style))
        elif style not in (3, 4, 5):
            # Legacy positive styles also use the rust/wear lookup.
            self.layers.add(3)

    def select(self, document, full):
        # Validate even dead branches and the aggregate expansion budget first.
        self.declared = full.report["styles"]
        self.kept = [key for key in self.declared if key in self.styles]
        if self.kept == self.declared:
            return full
        if not self.kept:
            return None
        styles = {str(k): document["styles"][str(k)] for k in self.kept}
        return compile_graph({**document, "styles": styles})

    def finish(self, enabled):
        # A graph style without a definition falls back to procedural wear.
        if self.styles.difference(self.kept):
            self.layers.add(3)
        if "textures" not in enabled:
            self.layers.clear()
        elif enabled & {"terrain", "worlds", "models", "partition", "virtual_geometry"}:
            # Generated or streamed material assignments can address the full palette.
            self.layers.update(range(7))
        return dict(styles=self.kept, stripped_styles=sorted(set(self.declared)-set(self.kept)),
                    texture_layers=sorted(self.layers))


def specialize_layers(code, layers):
    """Retain authored indices for material logic, compact only the array lookup."""
    if len(layers) == 7 or not layers:
        return code
    lookup = [layers.index(i) if i in layers else 0 for i in range(7)]
    marker = "let layer = sourceLayer;"
    if code.count(marker) != 1:
        raise ValueError("Expected one triplanar layer lookup in geometry.wgsl")
    return code.replace(marker, "let layer = array<i32,7>(" + ",".join(map(str, lookup)) + ")[sourceLayer];")
