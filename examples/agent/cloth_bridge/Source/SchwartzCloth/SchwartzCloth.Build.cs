using UnrealBuildTool;

public class SchwartzCloth : ModuleRules
{
    public SchwartzCloth(ReadOnlyTargetRules target) : base(target)
    {
        PCHUsage = PCHUsageMode.NoPCHs;
        PublicDependencyModuleNames.AddRange(new[] { "Core", "CoreUObject", "Engine" });
        PrivateDependencyModuleNames.AddRange(new[] {
            "ChaosClothAssetEngine", "ClothingSystemRuntimeInterface"
        });
    }
}
