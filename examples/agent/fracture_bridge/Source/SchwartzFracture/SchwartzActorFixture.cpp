#include "SchwartzActorFixture.h"

#include "Components/PrimitiveComponent.h"
#include "EdGraph/EdGraph.h"
#include "EdGraph/EdGraphPin.h"
#include "EdGraphSchema_K2.h"
#include "Engine/Blueprint.h"
#include "Engine/StaticMeshActor.h"
#include "InputCoreTypes.h"
#include "K2Node_CallFunction.h"
#include "K2Node_CustomEvent.h"
#include "K2Node_FunctionEntry.h"
#include "K2Node_IfThenElse.h"
#include "K2Node_InputKey.h"
#include "K2Node_VariableGet.h"
#include "K2Node_VariableSet.h"
#include "Kismet/KismetMathLibrary.h"
#include "Kismet2/BlueprintEditorUtils.h"
#include "Kismet2/KismetEditorUtilities.h"
#include "UObject/UnrealType.h"

namespace SchwartzActorGraph
{
using K2 = UEdGraphSchema_K2;

template <class T, class F>
T* PlaceNode(UEdGraph* Graph, int32 X, int32 Y, F Init)
{
    FGraphNodeCreator<T> Creator(*Graph);
    T* Node = Creator.CreateNode(false);
    Node->NodePosX = X;
    Node->NodePosY = Y;
    Init(Node);
    Creator.Finalize();
    return Node;
}

bool Wire(UEdGraphPin* Source, UEdGraphPin* Target)
{
    return Source && Target && GetDefault<K2>()->TryCreateConnection(Source, Target);
}

bool Literal(UEdGraphNode* Node, FName Name, const TCHAR* Value)
{
    auto* Pin = Node ? Node->FindPin(Name, EGPD_Input) : nullptr;
    if (!Pin) return false;
    Pin->DefaultValue = Value;
    return true;
}
}

FString USchwartzActorFixture::CreatePulseRules(UBlueprint* Blueprint)
{
    using namespace SchwartzActorGraph;
    if (!IsRunningCommandlet() ||
        FPlatformMisc::GetEnvironmentVariable(TEXT("SCHWARTZ_ACTOR_FIXTURE")) != TEXT("1") ||
        !IsValid(Blueprint) || Blueprint->GetPathName() != TEXT("/Game/Actors/BP_Pulse.BP_Pulse") ||
        Blueprint->ParentClass != AStaticMeshActor::StaticClass() ||
        Blueprint->UbergraphPages.Num() != 1 || !Blueprint->UbergraphPages[0] || !Blueprint->NewVariables.IsEmpty())
        return TEXT("Expected a fresh ActorLab BP_Pulse");
    UEdGraph* Graph = Blueprint->UbergraphPages[0];
    for (UEdGraphNode* Node : Graph->Nodes)
        if (!Node || !Node->IsA<UK2Node_Event>() ||
            Node->Pins.ContainsByPredicate([](const UEdGraphPin* Pin) { return Pin && Pin->HasAnyConnections(); }))
            return TEXT("Refusing to overwrite an existing actor graph");

    const FName Heavy(TEXT("bHeavy")), Count(TEXT("LaunchCount")), Launch(TEXT("Launch"));
    FEdGraphPinType Flag, Number;
    Flag.PinCategory = K2::PC_Boolean;
    Number.PinCategory = K2::PC_Int;
    if (!FBlueprintEditorUtils::AddMemberVariable(Blueprint, Heavy, Flag, TEXT("false")) ||
        !FBlueprintEditorUtils::AddMemberVariable(Blueprint, Count, Number, TEXT("0")))
        return TEXT("Could not declare pulse members");
    FBlueprintEditorUtils::SetBlueprintOnlyEditableFlag(Blueprint, Heavy, false);

    // Install a signature first so K2 can resolve the parameterless self call.
    UEdGraph* Body = Graph;
    UEdGraphNode* Entry = nullptr;
    if (FPlatformMisc::GetEnvironmentVariable(TEXT("SCHWARTZ_ACTOR_FUNCTION")) == TEXT("1"))
    {
        Body = FBlueprintEditorUtils::CreateNewGraph(Blueprint, Launch, UEdGraph::StaticClass(), K2::StaticClass());
        if (!Body) return TEXT("Cannot create the Launch function graph");
        FBlueprintEditorUtils::AddFunctionGraph<UClass>(Blueprint, Body, true, nullptr);
        for (UEdGraphNode* Node : Body->Nodes)
            if (Node && Node->IsA<UK2Node_FunctionEntry>()) Entry = Node;
        if (!Entry) return TEXT("Missing Launch function entry");
        Entry->NodePosX = 480;
        Entry->NodePosY = 450;
    }
    else
    {
        Entry = PlaceNode<UK2Node_CustomEvent>(Graph, 480, 450, [Launch](auto* Node) {
            Node->CustomFunctionName = Launch;
            Node->bOverrideFunction = false;
        });
        FBlueprintEditorUtils::MarkBlueprintAsStructurallyModified(Blueprint);
    }
    auto* Key = PlaceNode<UK2Node_InputKey>(Graph, 480, 50, [](auto* Node) {
        Node->InputKey = EKeys::J;
        Node->bConsumeInput = false;
    });
    auto* Invoke = PlaceNode<UK2Node_CallFunction>(Graph, 830, 50, [Launch](auto* Node) {
        Node->FunctionReference.SetSelfMember(Launch);
    });
    if (!Wire(Key->FindPin(TEXT("Pressed")), Invoke->FindPin(K2::PN_Execute)))
        return TEXT("Failed to connect J to self.Launch");

    Graph = Body;

    auto Call = [Graph](UClass* Owner, FName Name, int32 X, int32 Y) -> UK2Node_CallFunction*
    {
        UFunction* Fn = Owner->FindFunctionByName(Name);
        if (!Fn) return nullptr;
        return PlaceNode<UK2Node_CallFunction>(Graph, X, Y, [Fn](auto* Node) { Node->SetFromFunction(Fn); });
    };
    auto* GetCount = PlaceNode<UK2Node_VariableGet>(Graph, 420, 660, [Count](auto* N) { N->VariableReference.SetSelfMember(Count); });
    auto* Sum = Call(UKismetMathLibrary::StaticClass(), TEXT("Add_IntInt"), 650, 660);
    auto* Inc = PlaceNode<UK2Node_VariableSet>(Graph, 830, 450, [Count](auto* N) { N->VariableReference.SetSelfMember(Count); });
    if (!Literal(Sum, TEXT("B"), TEXT("1")) ||
        !Wire(GetCount->GetValuePin(), Sum->FindPin(TEXT("A"))) ||
        !Wire(Sum->FindPin(K2::PN_ReturnValue), Inc->FindPin(Count, EGPD_Input)) ||
        !Wire(Entry->FindPin(K2::PN_Then), Inc->FindPin(K2::PN_Execute)))
        return TEXT("Failed to wire the per-instance count");

    auto* Mesh = FindFProperty<FObjectPropertyBase>(AStaticMeshActor::StaticClass(), TEXT("StaticMeshComponent"));
    if (!Mesh) return TEXT("Missing static mesh component property");
    auto Attach = [Graph, Mesh](UK2Node_CallFunction* Action, int32 X, int32 Y) {
        auto* Get = PlaceNode<UK2Node_VariableGet>(Graph, X, Y, [Mesh](auto* Node) {
            Node->SetFromProperty(Mesh, true, AStaticMeshActor::StaticClass());
        });
        return Wire(Get->GetValuePin(), Action->FindPin(K2::PN_Self));
    };

    auto* Sim = Call(UPrimitiveComponent::StaticClass(), TEXT("SetSimulatePhysics"), 1180, 450);
    auto* Branch = PlaceNode<UK2Node_IfThenElse>(Graph, 1620, 450, [](auto*) {});
    auto* GetHeavy = PlaceNode<UK2Node_VariableGet>(Graph, 1430, 730, [Heavy](auto* N) { N->VariableReference.SetSelfMember(Heavy); });
    if (!Literal(Sim, TEXT("bSimulate"), TEXT("true")) || !Attach(Sim, 950, 740) ||
        !Wire(Inc->FindPin(K2::PN_Then), Sim->FindPin(K2::PN_Execute)) ||
        !Wire(Sim->FindPin(K2::PN_Then), Branch->FindPin(K2::PN_Execute)) ||
        !Wire(GetHeavy->GetValuePin(), Branch->GetConditionPin()))
        return TEXT("Failed to wire body activation or weight branch");
    for (bool IsHeavy : {true, false})
    {
        const int32 Y = IsHeavy ? 450 : 890;
        auto* Push = Call(UPrimitiveComponent::StaticClass(), TEXT("AddImpulse"), 2080, Y);
        if (!Literal(Push, TEXT("Impulse"), IsHeavy ? TEXT("0,0,420") : TEXT("0,0,650")) ||
            !Literal(Push, TEXT("bVelChange"), TEXT("true")) || !Attach(Push, 1840, Y + 250) ||
            !Wire(IsHeavy ? Branch->FindPin(K2::PN_Then) : Branch->GetElsePin(), Push->FindPin(K2::PN_Execute)))
            return TEXT("Failed to wire a self impulse");
    }

    FBlueprintEditorUtils::MarkBlueprintAsStructurallyModified(Blueprint);
    FKismetEditorUtilities::CompileBlueprint(Blueprint);
    if (Blueprint->Status == BS_Error) return TEXT("BP_Pulse failed to compile");
    Blueprint->MarkPackageDirty();
    return {};
}
