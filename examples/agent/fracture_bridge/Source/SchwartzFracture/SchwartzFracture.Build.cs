using UnrealBuildTool;

public class SchwartzFracture : ModuleRules
{
    public SchwartzFracture(ReadOnlyTargetRules target) : base(target)
    {
        PCHUsage = PCHUsageMode.NoPCHs;
        PublicDependencyModuleNames.AddRange(new[] { "Core", "CoreUObject", "Engine", "GeometryCollectionEngine" });
        PrivateDependencyModuleNames.AddRange(new[] { "Chaos", "Json", "Landscape", "BlueprintGraph", "UnrealEd", "InputCore" });
    }
}
