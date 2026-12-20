#pragma once

#include "CoreMinimal.h"
#include "Kismet/BlueprintFunctionLibrary.h"
#include "SchwartzHeightfieldLibrary.generated.h"

class ALandscape;

UCLASS()
class USchwartzHeightfieldLibrary : public UBlueprintFunctionLibrary
{
    GENERATED_BODY()

public:
    /** Read a rectangular region of saved complex collision heights with their grid transform. */
    UFUNCTION(BlueprintCallable, Category = "Schwartz")
    static TArray<int32> ReadCollisionGrid(ALandscape* Landscape, FTransform& Grid);
};
