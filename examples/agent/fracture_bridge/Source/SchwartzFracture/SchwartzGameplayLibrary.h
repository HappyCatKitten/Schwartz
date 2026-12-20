#pragma once

#include "CoreMinimal.h"
#include "Kismet/BlueprintFunctionLibrary.h"
#include "SchwartzGameplayLibrary.generated.h"

class AActor;
class UWorld;

UCLASS()
class USchwartzGameplayLibrary : public UBlueprintFunctionLibrary
{
    GENERATED_BODY()

public:
    /** Inspect an existing Level Blueprint without running its graph. */
    UFUNCTION(BlueprintCallable, Category = "Schwartz")
    static FString ReadLevelRules(UWorld* World);

    /** Only for the explicit CollisionLab generator in a fresh example project. */
    UFUNCTION(BlueprintCallable, Category = "Schwartz")
    static FString CreateDemoRules(UWorld* World, AActor* Trigger, AActor* Launcher, AActor* Ball);
};
