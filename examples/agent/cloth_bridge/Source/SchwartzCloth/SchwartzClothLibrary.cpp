#include "SchwartzClothLibrary.h"
#include "ChaosClothAsset/ClothAssetBase.h"
#include "ChaosClothAsset/ClothComponent.h"
#include "ChaosClothAsset/ClothSimulationModel.h"
#include "ClothingAssetBase.h"
#include "Components/SkeletalMeshComponent.h"
#include "Engine/SkeletalMesh.h"
#include "Modules/ModuleManager.h"

IMPLEMENT_MODULE(FDefaultModuleImpl, SchwartzCloth)

TArray<FSchwartzPanel> USchwartzClothLibrary::ReadPanels(USceneComponent* Component)
{
    TArray<FSchwartzPanel> Result;
    if (!IsValid(Component))
        return Result;

    const FTransform Placement = Component->GetComponentTransform();
    auto Append = [&](TConstArrayView<FVector3f> Points, TConstArrayView<uint32> Triangles,
                      TConstArrayView<float> Distances)
    {
        if (Points.IsEmpty() || Triangles.IsEmpty())
            return;
        auto& Panel = Result.AddDefaulted_GetRef();
        Panel.HasMaxDistance = Points.Num() == Distances.Num();
        for (int32 I = 0; I < Points.Num(); ++I)
        {
            Panel.Positions.Add(Placement.TransformPosition(FVector(Points[I])));
            if (Panel.HasMaxDistance && Distances[I] <= UE_SMALL_NUMBER)
                Panel.Pins.Add(I);
        }
        for (uint32 Index : Triangles)
            Panel.Indices.Add(static_cast<int32>(Index));
    };

    if (const auto* Cloth = Cast<UChaosClothComponent>(Component))
    {
        const auto* Asset = Cloth->GetAsset();
        if (!Asset || !Asset->HasValidClothSimulationModels())
            return Result;
        for (int32 I = 0; I < Asset->GetNumClothSimulationModels(); ++I)
        {
            const auto Model = Asset->GetClothSimulationModel(I);
            if (!Model || !Model->IsValidLodIndex(0))
                continue;
            const auto& Weights = Model->ClothSimulationLodModels[0].WeightMaps;
            const auto* Map = Weights.Find(TEXT("MaxDistance"));
            Append(Model->GetPositions(0), Model->GetIndices(0),
                   Map ? TConstArrayView<float>(*Map) : TConstArrayView<float>());
        }
    }
    else if (const auto* Skin = Cast<USkeletalMeshComponent>(Component))
    {
        const USkeletalMesh* Mesh = Skin->GetSkeletalMeshAsset();
        if (!Mesh)
            return Result;
        for (const auto* Asset : Mesh->GetMeshClothingAssets())
        {
            if (!IsValid(Asset))
                continue;
            TArray<FVector3f> Points;
            TArray<uint32> Triangles;
            TArray<float> Distances;
            Asset->GetSimulationMesh(0, Points, Triangles, Distances);
            Append(Points, Triangles, Distances);
        }
    }
    return Result;
}
