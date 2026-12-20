#include "SchwartzChannelsLibrary.h"
#include "Components/PrimitiveComponent.h"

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
