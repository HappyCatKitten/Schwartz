#pragma once

#include "CoreMinimal.h"
#include "Kismet/BlueprintFunctionLibrary.h"
#include "SchwartzRagdollLibrary.generated.h"

class USkeletalMeshComponent;

UCLASS()
class USchwartzRagdollLibrary : public UBlueprintFunctionLibrary
{
    GENERATED_BODY()

public:
    UFUNCTION(BlueprintCallable, Category = "Schwartz")
    static FString ReadRagdoll(USkeletalMeshComponent* Component);
};
