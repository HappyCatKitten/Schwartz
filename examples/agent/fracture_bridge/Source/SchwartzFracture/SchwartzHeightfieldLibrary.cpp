#include "SchwartzHeightfieldLibrary.h"
#include "Landscape.h"
#include "LandscapeInfo.h"
#include "LandscapeHeightfieldCollisionComponent.h"

TArray<int32> USchwartzHeightfieldLibrary::ReadCollisionGrid(ALandscape* Landscape, FTransform& Grid)
{
    Grid = FTransform::Identity;
    ULandscapeInfo* Info = IsValid(Landscape) ? Landscape->GetLandscapeInfo() : nullptr;
    if (!Info || Info->XYtoCollisionComponentMap.IsEmpty())
        return {};

    FIntPoint Low(MAX_int32, MAX_int32);
    FIntPoint High(MIN_int32, MIN_int32);
    const auto& Tiles = Info->XYtoCollisionComponentMap;
    for (const auto& Tile : Tiles)
    {
        Low = Low.ComponentMin(Tile.Key);
        High = High.ComponentMax(Tile.Key);
    }
    const auto* First = Tiles.FindRef(Low);
    if (!IsValid(First))
        return {};
    const int32 Quads = First->CollisionSizeQuads;
    const int64 Columns = int64(High.X) - Low.X + 1;
    const int64 Rows = int64(High.Y) - Low.Y + 1;
    if (Quads < 1 || Quads > 1024 || Columns > Tiles.Num() || Rows > Tiles.Num() ||
        Columns * Rows != Tiles.Num())
        return {};
    const int64 Width = Columns * Quads + 1;
    const int64 Height = Rows * Quads + 1;
    if (Width > 1000000 || Height > 1000000 || Width * Height > 1000000)
        return {};

    Grid = First->GetComponentTransform();
    const float Step = First->CollisionScale;
    Grid.SetScale3D(Grid.GetScale3D() * FVector(Step, Step, 1));
    TArray<int32> Data;
    Data.Init(-1, int32(Width * Height) + 2);
    Data[0] = int32(Width);
    Data[1] = int32(Height);
    for (const auto& Tile : Tiles)
    {
        auto* Component = Tile.Value;
        if (!IsValid(Component) || Component->CollisionSizeQuads != Quads ||
            Component->CollisionScale != Step ||
            Component->CollisionHeightData.GetBulkDataSize() < int64(sizeof(uint16)) * (Quads + 1) * (Quads + 1))
            return {};
        const int32 X0 = (Tile.Key.X - Low.X) * Quads;
        const int32 Y0 = (Tile.Key.Y - Low.Y) * Quads;
        const auto* Samples = static_cast<const uint16*>(Component->CollisionHeightData.LockReadOnly());
        if (Samples)
        {
            for (int32 Y = 0; Y <= Quads; ++Y)
                for (int32 X = 0; X <= Quads; ++X)
                    Data[2 + (Y0 + Y) * int32(Width) + X0 + X] = Samples[Y * (Quads + 1) + X];
        }
        Component->CollisionHeightData.Unlock();
        if (!Samples)
            return {};
    }
    return Data;
}
