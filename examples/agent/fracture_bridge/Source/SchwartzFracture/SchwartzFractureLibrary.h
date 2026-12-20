#pragma once

#include "CoreMinimal.h"
#include "Kismet/BlueprintFunctionLibrary.h"
#include "SchwartzFractureLibrary.generated.h"

class UGeometryCollectionComponent;
class UGeometryCollection;

UCLASS()
class USchwartzFractureLibrary : public UBlueprintFunctionLibrary
{
    GENERATED_BODY()

public:
    UFUNCTION(BlueprintCallable, Category = "Schwartz")
    static FString ReadCollection(UGeometryCollectionComponent* Component);
    // Creates a new in-memory test asset only. Saving it is up to the test harness.
    UFUNCTION(BlueprintCallable, Category = "Schwartz|Tests")
    static UGeometryCollection* CreateFractureSpecimen();
};
