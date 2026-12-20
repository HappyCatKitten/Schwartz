using UnrealBuildTool;

public class SchwartzRagdoll : ModuleRules
{
    public SchwartzRagdoll(ReadOnlyTargetRules target) : base(target)
    {
        PCHUsage = PCHUsageMode.NoPCHs;
        PublicDependencyModuleNames.AddRange(new[] { "Core", "CoreUObject", "Engine" });
        PrivateDependencyModuleNames.AddRange(new[] { "Json", "PhysicsCore" });
    }
}
