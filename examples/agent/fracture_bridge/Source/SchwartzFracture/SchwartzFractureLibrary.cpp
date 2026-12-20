#include "SchwartzFractureLibrary.h"
#include "MaterialDomain.h"
#include "Policies/CondensedJsonPrintPolicy.h"
#include "GeometryCollection/GeometryCollectionComponent.h"
#include "GeometryCollection/GeometryCollectionObject.h"
#include "GeometryCollection/GeometryCollection.h"
#include "GeometryCollection/GeometryCollectionAlgo.h"
#include "GeometryCollection/GeometryCollectionClusteringUtility.h"
#include "GeometryCollection/Facades/CollectionAnchoringFacade.h"
#include "GeometryCollection/Facades/CollectionConnectionGraphFacade.h"
#include "Materials/Material.h"
#include "Misc/PackageName.h"
#include "Modules/ModuleManager.h"
#include "Serialization/JsonWriter.h"
#include "UObject/Package.h"

IMPLEMENT_MODULE(FDefaultModuleImpl, SchwartzFracture)

FString USchwartzFractureLibrary::ReadCollection(UGeometryCollectionComponent* Component)
{
    const UGeometryCollection* Asset = Component ? Component->GetRestCollection() : nullptr;
    if (!Asset || !Asset->GetGeometryCollection().IsValid())
        return {};
    const FGeometryCollection& Data = *Asset->GetGeometryCollection();
    if (Data.Vertex.Num() > 500000 || Data.Indices.Num() > 500000 || Data.Transform.Num() > 4096)
        return TEXT("{\"error\":\"Split the collection before export (500k vertices/faces or 4096 bones).\"}");

    // Vertex positions are in the bone frame, independent of the mass frame.
    TArray<FTransform> Frames;
    GeometryCollectionAlgo::GlobalMatrices(Data.Transform, Data.Parent, Frames);
    const Chaos::Facades::FCollectionAnchoringFacade Anchors(Data);
    const GeometryCollection::Facades::FCollectionConnectionGraphFacade Graph(Data);
    const auto* Masses = Data.FindAttribute<float>(TEXT("Mass"), FTransformCollection::TransformGroup);
    const bool HasUV = Data.NumUVLayers() > 0;
    FString Result;
    auto Json = TJsonWriterFactory<TCHAR, TCondensedJsonPrintPolicy<TCHAR>>::Create(&Result);
    auto Vector = [&Json](const auto& V)
    {
        Json->WriteValue(V.X);
        Json->WriteValue(V.Y);
        Json->WriteValue(V.Z);
    };

    Json->WriteObjectStart();
    Json->WriteArrayStart(TEXT("body_types"));
    for (int32 I = 0; I < Data.SimulationType.Num(); ++I)
        Json->WriteValue(Data.SimulationType[I]);
    Json->WriteArrayEnd();
    Json->WriteArrayStart(TEXT("parents"));
    for (int32 I = 0; I < Data.Parent.Num(); ++I)
        Json->WriteValue(Data.Parent[I]);
    Json->WriteArrayEnd();
    Json->WriteArrayStart(TEXT("anchors"));
    for (int32 I = 0; I < Frames.Num(); ++I)
    {
        bool Fixed = Anchors.HasAnchoredAttribute() && Anchors.IsAnchored(I);
        if (Anchors.HasInitialDynamicStateAttribute())
        {
            const auto State = Anchors.GetInitialDynamicState(I);
            Fixed |= State == Chaos::EObjectStateType::Static || State == Chaos::EObjectStateType::Kinematic;
        }
        if (Fixed) Json->WriteValue(I);
    }
    Json->WriteArrayEnd();
    Json->WriteArrayStart(TEXT("edges"));
    if (Graph.IsValid())
    {
        for (int32 E = 0; E < Graph.NumConnections(); ++E)
        {
            const auto Pair = Graph.GetConnection(E);
            Json->WriteArrayStart();
            Json->WriteValue(Pair.Key);
            Json->WriteValue(Pair.Value);
            Json->WriteArrayEnd();
        }
    }
    Json->WriteArrayEnd();
    Json->WriteArrayStart(TEXT("pieces"));
    for (int32 G = 0; G < Data.TransformIndex.Num(); ++G)
    {
        const int32 Bone = Data.TransformIndex[G];
        if (!Frames.IsValidIndex(Bone) || !Data.IsRigid(Bone)) continue;
        const int32 First = Data.VertexStart[G];
        const int32 Last = First + Data.VertexCount[G];
        const int32 FaceEnd = Data.FaceStart[G] + Data.FaceCount[G];
        if (First < 0 || Last > Data.Vertex.Num() || Data.FaceStart[G] < 0 || FaceEnd > Data.Indices.Num())
            return TEXT("{\"error\":\"Invalid geometry collection range.\"}");

        const FTransform World = Frames[Bone] * Component->GetComponentTransform();
        Json->WriteObjectStart();
        Json->WriteValue(TEXT("id"), Bone);
        if (Masses && (*Masses)[Bone] > 0.f)
            Json->WriteValue(TEXT("mass"), (*Masses)[Bone]);
        Json->WriteArrayStart(TEXT("p"));
        Vector(World.GetLocation());
        Json->WriteArrayEnd();
        Json->WriteArrayStart(TEXT("q"));
        Vector(World.GetRotation());
        Json->WriteValue(World.GetRotation().W);
        Json->WriteArrayEnd();
        Json->WriteArrayStart(TEXT("s"));
        Vector(World.GetScale3D());
        Json->WriteArrayEnd();
        Json->WriteArrayStart(TEXT("vertices"));
        for (int32 I = First; I < Last; ++I)
        {
            Json->WriteArrayStart();
            Vector(Data.Vertex[I]);
            Vector(Data.Normal[I]);
            if (HasUV)
            {
                const auto UV = Data.GetUV(I, 0);
                Json->WriteValue(UV.X);
                Json->WriteValue(UV.Y);
            }
            Json->WriteArrayEnd();
        }
        Json->WriteArrayEnd();
        Json->WriteArrayStart(TEXT("faces"));
        for (int32 I = Data.FaceStart[G]; I < FaceEnd; ++I)
        {
            if (!Data.Visible[I]) continue;
            Json->WriteArrayStart();
            for (int K = 0; K < 3; ++K) Json->WriteValue(Data.Indices[I][K] - First);
            Json->WriteValue(Data.MaterialID[I]);
            Json->WriteArrayEnd();
        }
        Json->WriteArrayEnd();
        Json->WriteObjectEnd();
    }
    Json->WriteArrayEnd();
    Json->WriteObjectEnd();
    Json->Close();
    return Result;
}

UGeometryCollection* USchwartzFractureLibrary::CreateFractureSpecimen()
{
    // Three original asymmetric triangular prisms. A non-box shape catches
    // accidental proxy exports and the offset pivot exercises local coordinates.
    const TCHAR* PackageName = TEXT("/Game/SchwartzFractureSpecimen");
    if (FPackageName::DoesPackageExist(PackageName) || FindPackage(nullptr, PackageName))
        return nullptr;
    FGeometryCollection Data;
    TArray<float> Points = {-40,-32,0, 40,-32,0, -18,34,0, -40,-32,60, 40,-32,60, -18,34,60};
    TArray<int32> Faces = {0,2,1, 3,4,5, 0,1,4, 0,4,3, 1,2,5, 1,5,4, 2,0,3, 2,3,5};
    TUniquePtr<FGeometryCollection> Prism(FGeometryCollection::NewGeometryCollection(Points, Faces));
    if (!Prism) return nullptr;
    Prism->SimulationType[0] = FGeometryCollection::FST_Rigid;
    for (int I = 0; I < 3; ++I)
        Data.AppendGeometry(*Prism, 0, true, FTransform(FVector(0, 0, I * 60)));
    FGeometryCollectionClusteringUtility::ClusterAllBonesUnderNewRoot(&Data);
    Chaos::Facades::FCollectionAnchoringFacade Supports(Data);
    Supports.AddAnchoredAttribute();
    Supports.SetAnchored(0, true);
    GeometryCollection::Facades::FCollectionConnectionGraphFacade Bonds(Data);
    Bonds.DefineSchema();
    Bonds.Connect(0, 1);
    Bonds.Connect(1, 2);
    auto* NewAsset = NewObject<UGeometryCollection>(CreatePackage(PackageName),
        TEXT("SchwartzFractureSpecimen"), RF_Public | RF_Standalone);
    TArray<UMaterialInterface*> Slots = {UMaterial::GetDefaultMaterial(MD_Surface)};
    NewAsset->ResetFrom(Data, Slots, false);
    NewAsset->CreateSimulationDataIfNeeded();
    return NewAsset;
}
