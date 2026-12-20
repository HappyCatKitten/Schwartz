#pragma once

#include "CoreMinimal.h"
#include "Kismet/BlueprintFunctionLibrary.h"
#include "SchwartzFlowFixture.generated.h"

class UWorld;

/** Commandlet-only writer for the isolated FlowLab example. */
UCLASS()
class USchwartzFlowFixture : public UBlueprintFunctionLibrary
{
    GENERATED_BODY()

public:
    UFUNCTION(BlueprintCallable, Category = "Schwartz")
    static FString CreateFlowRules(UWorld* World);
};
