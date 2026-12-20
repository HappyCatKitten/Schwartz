#pragma once

#include "CoreMinimal.h"
#include "Kismet/BlueprintFunctionLibrary.h"
#include "SchwartzActorFixture.generated.h"

class UBlueprint;

/** Only used by the explicit ActorLab fixture generator. */
UCLASS()
class USchwartzActorFixture : public UBlueprintFunctionLibrary
{
    GENERATED_BODY()

public:
    UFUNCTION(BlueprintCallable, Category = "Schwartz")
    static FString CreatePulseRules(UBlueprint* Blueprint);
};
