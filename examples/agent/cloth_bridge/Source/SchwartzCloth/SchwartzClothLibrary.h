#pragma once

#include "CoreMinimal.h"
#include "Kismet/BlueprintFunctionLibrary.h"
#include "SchwartzClothLibrary.generated.h"

USTRUCT(BlueprintType)
struct FSchwartzPanel
{
    GENERATED_BODY()

    UPROPERTY(BlueprintReadOnly, Category="Schwartz")
    TArray<FVector> Positions;
    UPROPERTY(BlueprintReadOnly, Category="Schwartz")
    TArray<int32> Indices;
    UPROPERTY(BlueprintReadOnly, Category="Schwartz")
    TArray<int32> Pins;
    UPROPERTY(BlueprintReadOnly, Category="Schwartz")
    bool HasMaxDistance = false;
};

UCLASS()
class SCHWARTZCLOTH_API USchwartzClothLibrary : public UBlueprintFunctionLibrary
{
    GENERATED_BODY()
public:
    UFUNCTION(BlueprintCallable, Category="Schwartz")
    static TArray<FSchwartzPanel> ReadPanels(USceneComponent* Component);
};
