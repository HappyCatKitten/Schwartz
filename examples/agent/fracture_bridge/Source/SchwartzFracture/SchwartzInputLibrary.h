#pragma once

#include "CoreMinimal.h"
#include "Kismet/BlueprintFunctionLibrary.h"
#include "SchwartzInputLibrary.generated.h"

/** Read the wiring of the selected player classes without starting gameplay. */
UCLASS()
class USchwartzInputLibrary : public UBlueprintFunctionLibrary
{
    GENERATED_BODY()

public:
    UFUNCTION(BlueprintCallable, Category = "Schwartz")
    static FString ReadInputGraph(UClass* OwnerClass);
};
