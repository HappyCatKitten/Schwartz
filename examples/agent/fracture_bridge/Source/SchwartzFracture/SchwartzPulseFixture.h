#pragma once

#include "CoreMinimal.h"
#include "Kismet/BlueprintFunctionLibrary.h"
#include "SchwartzPulseFixture.generated.h"

class ATriggerBox;
class UWorld;

/** Writes the PulseLock example's stock UE graph in a fresh commandlet project. */
UCLASS()
class USchwartzPulseFixture : public UBlueprintFunctionLibrary
{
    GENERATED_BODY()

public:
    UFUNCTION(BlueprintCallable, Category = "Schwartz")
    static FString CreatePulseLock(UWorld* World, ATriggerBox* Gate);
};
