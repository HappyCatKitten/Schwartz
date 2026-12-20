#include "SchwartzChannelsLibrary.h"
#include "Components/PrimitiveComponent.h"
#include "PhysicsEngine/RadialForceComponent.h"
#include "UObject/UnrealType.h"

TArray<int32> USchwartzChannelsLibrary::ReadChannels(UPrimitiveComponent* Component)
{
    TArray<int32> Values;
    if (IsValid(Component))
    {
        Values.Add(static_cast<int32>(Component->GetCollisionObjectType()));
        for (int32 Slot = 0; Slot < static_cast<int32>(ECC_OverlapAll_Deprecated); ++Slot)
        {
            Values.Add(static_cast<int32>(Component->GetCollisionResponseToChannel(
                static_cast<ECollisionChannel>(Slot))));
        }
    }
    return Values;
}

TArray<int32> USchwartzChannelsLibrary::ReadRadialChannels(URadialForceComponent* Component)
{
    TArray<int32> Result;
    // ObjectTypesToAffect is protected and editor-visible. Read its reflected
    // values without changing the component or its cached physics query.
    const FArrayProperty* Property = FindFProperty<FArrayProperty>(
        URadialForceComponent::StaticClass(), TEXT("ObjectTypesToAffect"));
    if (IsValid(Component) && Property && CastField<FByteProperty>(Property->Inner))
    {
        using FObjectTypes = TArray<TEnumAsByte<EObjectTypeQuery>>;
        const auto* Types = Property->ContainerPtrToValuePtr<FObjectTypes>(Component);
        for (const auto& Type : *Types)
        {
            const ECollisionChannel Slot = UEngineTypes::ConvertToCollisionChannel(Type.GetValue());
            if (Slot < ECC_OverlapAll_Deprecated)
            {
                Result.AddUnique(static_cast<int32>(Slot));
            }
        }
    }
    return Result;
}
