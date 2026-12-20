#include "SchwartzRagdollLibrary.h"
#include "Components/SkeletalMeshComponent.h"
#include "Engine/SkeletalMesh.h"
#include "Modules/ModuleManager.h"
#include "PhysicalMaterials/PhysicalMaterial.h"
#include "PhysicsEngine/PhysicsAsset.h"
#include "PhysicsEngine/PhysicsConstraintTemplate.h"
#include "PhysicsEngine/SkeletalBodySetup.h"
#include "Policies/CondensedJsonPrintPolicy.h"
#include "Rendering/SkeletalMeshModel.h"
#include "Serialization/JsonWriter.h"

IMPLEMENT_MODULE(FDefaultModuleImpl, SchwartzRagdoll)

namespace
{
    struct FParticle
    {
        FName Name;
        int32 Index;
        int32 Bone;
        FTransform World;
    };

    double Angle(EAngularConstraintMotion Motion, double Limit)
    {
        if (Motion == ACM_Free) return 180.;
        return Motion == ACM_Locked ? 0. : FMath::Clamp(Limit, 0., 180.);
    }
}

FString USchwartzRagdollLibrary::ReadRagdoll(USkeletalMeshComponent* Component)
{
    const USkeletalMesh* Mesh = Component ? Component->GetSkeletalMeshAsset() : nullptr;
    const UPhysicsAsset* Asset = Mesh ? Component->GetPhysicsAsset() : nullptr;
    if (!Asset || Asset->SkeletalBodySetups.IsEmpty()) return {};
    bool Simulating = Component->BodyInstance.bSimulatePhysics;
    for (const USkeletalBodySetup* Body : Asset->SkeletalBodySetups)
        Simulating |= Body && Body->PhysicsType == PhysType_Simulated;
    if (!Simulating) return {};
    if (Asset->SkeletalBodySetups.Num() > 256)
        return TEXT("{\"error\":\"More than 256 physics bodies in one skeleton\"}");

    const FReferenceSkeleton& Skeleton = Mesh->GetRefSkeleton();
    TArray<FTransform> Rest;
    Skeleton.GetBoneAbsoluteTransforms(Rest);
    const auto& LivePose = Component->GetComponentSpaceTransforms();
    const auto& Pose = LivePose.Num() == Rest.Num() ? LivePose : Rest;
    const auto& Placement = Component->GetComponentTransform();
    TArray<FParticle> Bodies;
    TMap<FName, int32> BodyByName;
    TArray<int32> BoneOwner;
    BoneOwner.Init(INDEX_NONE, Rest.Num());

    FString Result;
    auto Json = TJsonWriterFactory<TCHAR, TCondensedJsonPrintPolicy<TCHAR>>::Create(&Result);
    auto Vector = [&](const FVector& V)
    {
        Json->WriteValue(V.X);
        Json->WriteValue(V.Y);
        Json->WriteValue(V.Z);
    };
    auto Field = [&](const TCHAR* Name, const FVector& V)
    {
        Json->WriteArrayStart(Name);
        Vector(V);
        Json->WriteArrayEnd();
    };
    Json->WriteObjectStart();
    Json->WriteValue(TEXT("source"), Asset->GetPathName());
    Json->WriteArrayStart(TEXT("bodies"));
    for (int32 I = 0; I < Asset->SkeletalBodySetups.Num(); ++I)
    {
        const USkeletalBodySetup* Setup = Asset->SkeletalBodySetups[I];
        if (!Setup) continue;
        const int32 Bone = Skeleton.FindBoneIndex(Setup->BoneName);
        if (!Rest.IsValidIndex(Bone)) continue;
        const auto& Shapes = Setup->AggGeom;
        const auto& Defaults = Setup->DefaultInstance;
        const bool Dynamic = Setup->PhysicsType == PhysType_Simulated ||
            (Setup->PhysicsType == PhysType_Default && Component->BodyInstance.bSimulatePhysics);
        FString Shape;
        FVector Half = FVector::ZeroVector;
        FTransform Local = FTransform::Identity;
        bool Approx = false;
        if (Shapes.GetElementCount() == 1 && !Shapes.SphylElems.IsEmpty())
        {
            const auto& Capsule = Shapes.SphylElems[0];
            Local = Capsule.GetTransform();
            Shape = TEXT("capsule");
            Half = FVector(Capsule.Radius, Capsule.Radius, Capsule.Length * .5);
        }
        else if (Shapes.GetElementCount() == 1 && !Shapes.SphereElems.IsEmpty())
        {
            const auto& Sphere = Shapes.SphereElems[0];
            Local = Sphere.GetTransform();
            Shape = TEXT("sphere");
            Half = FVector(Sphere.Radius);
        }
        else if (Shapes.GetElementCount() == 1 && !Shapes.BoxElems.IsEmpty())
        {
            const auto& Box = Shapes.BoxElems[0];
            Local = Box.GetTransform();
            Shape = TEXT("box");
            Half = FVector(Box.X, Box.Y, Box.Z) * .5;
        }
        else
        {
            const auto Box = Shapes.CalcAABB(FTransform::Identity);
            if (!Box.IsValid) continue;
            Local.SetTranslation(Box.GetCenter());
            Shape = TEXT("box");
            Half = Box.GetExtent();
            Approx = true;
        }
        const FTransform World = Local * Pose[Bone] * Placement;
        const int32 Owner = Bodies.Add({Setup->BoneName, I, Bone, World});
        BoneOwner[Bone] = Owner;
        BodyByName.Add(Setup->BoneName, Owner);
        Json->WriteObjectStart();
        Json->WriteValue(TEXT("bone"), Setup->BoneName.ToString());
        Json->WriteValue(TEXT("simulate"), Dynamic);
        Json->WriteValue(TEXT("gravity"), Component->BodyInstance.bEnableGravity && Defaults.bEnableGravity);
        Json->WriteValue(TEXT("linear_damping"), Defaults.LinearDamping);
        Json->WriteValue(TEXT("angular_damping"), Defaults.AngularDamping);
        Json->WriteValue(TEXT("mass_kg"), Defaults.bOverrideMass ? Defaults.GetMassOverride() : Setup->CalculateMass(Component));
        if (const UPhysicalMaterial* Material = Setup->GetPhysMaterial())
        {
            Json->WriteValue(TEXT("friction"), Material->Friction);
            Json->WriteValue(TEXT("restitution"), Material->Restitution);
        }
        Json->WriteValue(TEXT("shape"), Shape);
        Json->WriteValue(TEXT("bounds"), Approx);
        Field(TEXT("half"), Half);
        Field(TEXT("p"), World.GetLocation());
        Field(TEXT("s"), World.GetScale3D());
        const FQuat Q = World.GetRotation();
        Json->WriteArrayStart(TEXT("q"));
        Vector(FVector(Q.X, Q.Y, Q.Z));
        Json->WriteValue(Q.W);
        Json->WriteArrayEnd();
        Json->WriteObjectEnd();
    }
    Json->WriteArrayEnd();
    if (Bodies.IsEmpty()) return TEXT("{\"error\":\"No usable bodies in the assigned skeleton\"}");

    Json->WriteArrayStart(TEXT("excluded"));
    for (int32 A = 0; A < Bodies.Num(); ++A)
        for (int32 B = 0; B < A; ++B)
            if (!Asset->IsCollisionEnabled(Bodies[A].Index, Bodies[B].Index))
            {
                Json->WriteArrayStart();
                Json->WriteValue(A);
                Json->WriteValue(B);
                Json->WriteArrayEnd();
            }
    Json->WriteArrayEnd();

    Json->WriteArrayStart(TEXT("joints"));
    for (const UPhysicsConstraintTemplate* Joint : Asset->ConstraintSetup)
    {
        if (!Joint) continue;
        const auto& C = Joint->DefaultInstance;
        const int32* A = BodyByName.Find(C.GetParentBoneName());
        const int32* B = BodyByName.Find(C.GetChildBoneName());
        if (!A || !B || *A == *B) continue;
        const FTransform Frame = C.GetRefFrame(EConstraintFrame::Frame2) * Pose[Bodies[*A].Bone] * Placement;
        Json->WriteObjectStart();
        Json->WriteValue(TEXT("a"), *A);
        Json->WriteValue(TEXT("b"), *B);
        Json->WriteValue(TEXT("translated"), C.GetLinearXMotion() != LCM_Locked ||
            C.GetLinearYMotion() != LCM_Locked || C.GetLinearZMotion() != LCM_Locked);
        Field(TEXT("p"), Frame.GetLocation());
        Field(TEXT("frame_x"), Frame.GetRotation().GetAxisX());
        Field(TEXT("frame_y"), Frame.GetRotation().GetAxisY());
        Field(TEXT("angular_limits"), FVector(
            Angle(C.GetAngularTwistMotion(), C.GetAngularTwistLimit()),
            Angle(C.GetAngularSwing2Motion(), C.GetAngularSwing2Limit()),
            Angle(C.GetAngularSwing1Motion(), C.GetAngularSwing1Limit())));
        Json->WriteValue(TEXT("disable_collision"), C.IsCollisionDisabled() ||
            !Asset->IsCollisionEnabled(Bodies[*A].Index, Bodies[*B].Index));
        if (C.IsLinearBreakable()) Json->WriteValue(TEXT("break_force"), C.GetLinearBreakThreshold());
        if (C.IsAngularBreakable()) Json->WriteValue(TEXT("break_torque"), C.GetAngularBreakThreshold());
        Json->WriteObjectEnd();
    }
    Json->WriteArrayEnd();

    // Bake the current pose once. Each triangle follows the body with the
    // greatest summed skin weight. Child bones inherit their nearest owner.
    for (int32 Bone = 0; Bone < Rest.Num(); ++Bone)
    {
        const int32 Parent = Skeleton.GetParentIndex(Bone);
        if (BoneOwner[Bone] == INDEX_NONE && Parent >= 0)
            BoneOwner[Bone] = BoneOwner[Parent];
    }
    const FSkeletalMeshModel* Model = Mesh->GetImportedModel();
    if (Model && !Model->LODModels.IsEmpty())
    {
        const auto& Lod = Model->LODModels[0];
        if (Lod.NumVertices > 250000 || Lod.IndexBuffer.Num() > 1500000)
            return TEXT("{\"error\":\"Split the skeletal mesh before export (250k vertices or 500k triangles).\"}");
        Json->WriteArrayStart(TEXT("sections"));
        for (const auto& Section : Lod.Sections)
        {
            if (Section.bDisabled || Section.SoftVertices.IsEmpty()) continue;
            Json->WriteObjectStart();
            Json->WriteValue(TEXT("slot"), Section.MaterialIndex);
            Json->WriteArrayStart(TEXT("vertices"));
            for (const FSoftSkinVertex& Vertex : Section.SoftVertices)
            {
                const FVector Local(Vertex.Position);
                const FVector Normal(Vertex.TangentZ.X, Vertex.TangentZ.Y, Vertex.TangentZ.Z);
                double Sum = 0;
                FVector P = FVector::ZeroVector, N = FVector::ZeroVector;
                TArray<TPair<int32,int32>, TInlineAllocator<12>> Weights;
                for (int32 K = 0; K < MAX_TOTAL_INFLUENCES; ++K)
                {
                    const int32 Weight = Vertex.InfluenceWeights[K];
                    const int32 Key = Vertex.InfluenceBones[K];
                    if (!Weight || !Section.BoneMap.IsValidIndex(Key)) continue;
                    const int32 Bone = Section.BoneMap[Key];
                    if (!Rest.IsValidIndex(Bone)) continue;
                    P += Pose[Bone].TransformPosition(Rest[Bone].InverseTransformPosition(Local)) * Weight;
                    N += Pose[Bone].TransformVectorNoScale(Rest[Bone].InverseTransformVectorNoScale(Normal)) * Weight;
                    Sum += Weight;
                    if (BoneOwner[Bone] != INDEX_NONE) Weights.Emplace(BoneOwner[Bone], Weight);
                }
                Json->WriteArrayStart();
                Vector(Placement.TransformPosition(Sum > 0 ? P / Sum : Local));
                Vector(Placement.TransformVectorNoScale(Sum > 0 ? N.GetSafeNormal() : Normal));
                Json->WriteValue(Vertex.UVs[0].X);
                Json->WriteValue(Vertex.UVs[0].Y);
                for (const auto& Weight : Weights)
                {
                    Json->WriteValue(Weight.Key);
                    Json->WriteValue(Weight.Value);
                }
                Json->WriteArrayEnd();
            }
            Json->WriteArrayEnd();
            Json->WriteArrayStart(TEXT("indices"));
            for (uint32 N = 0; N < Section.NumTriangles * 3 && Lod.IndexBuffer.IsValidIndex(Section.BaseIndex + N); ++N)
                Json->WriteValue(int32(Lod.IndexBuffer[Section.BaseIndex + N]) - int32(Section.BaseVertexIndex));
            Json->WriteArrayEnd();
            Json->WriteObjectEnd();
        }
        Json->WriteArrayEnd();
    }
    Json->WriteObjectEnd();
    Json->Close();
    return Result;
}
