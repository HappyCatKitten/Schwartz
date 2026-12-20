#pragma once

#include "CoreMinimal.h"
#include "Kismet/BlueprintFunctionLibrary.h"
#include "SchwartzChannelsLibrary.generated.h"

class UPrimitiveComponent;

UCLASS()
class USchwartzChannelsLibrary : public UBlueprintFunctionLibrary
{
    GENERATED_BODY()

public:
    /** Object type followed by all serialized channel responses, including project-defined slots. */
    UFUNCTION(BlueprintCallable, Category = "Schwartz")
    static TArray<int32> ReadChannels(UPrimitiveComponent* Component);
};
