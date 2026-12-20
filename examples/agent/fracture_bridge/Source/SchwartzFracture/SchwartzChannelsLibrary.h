#pragma once

#include "CoreMinimal.h"
#include "Kismet/BlueprintFunctionLibrary.h"
#include "SchwartzChannelsLibrary.generated.h"

class UPrimitiveComponent;
class URadialForceComponent;

UCLASS()
class USchwartzChannelsLibrary : public UBlueprintFunctionLibrary
{
    GENERATED_BODY()

public:
    /** Object type followed by all serialized channel responses, including project-defined slots. */
    UFUNCTION(BlueprintCallable, Category = "Schwartz")
    static TArray<int32> ReadChannels(UPrimitiveComponent* Component);

    /** Resolve the radial component's object queries using this project's channel table. */
    UFUNCTION(BlueprintCallable, Category = "Schwartz")
    static TArray<int32> ReadRadialChannels(URadialForceComponent* Component);
};
