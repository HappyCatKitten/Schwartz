#include "SchwartzFlowFixture.h"

#include "EdGraph/EdGraph.h"
#include "EdGraph/EdGraphPin.h"
#include "EdGraphSchema_K2.h"
#include "Engine/LevelScriptBlueprint.h"
#include "Engine/World.h"
#include "GameFramework/Actor.h"
#include "InputCoreTypes.h"
#include "K2Node_CallFunction.h"
#include "K2Node_Event.h"
#include "K2Node_ExecutionSequence.h"
#include "K2Node_IfThenElse.h"
#include "K2Node_InputKey.h"
#include "K2Node_VariableGet.h"
#include "K2Node_VariableSet.h"
#include "Kismet/KismetMathLibrary.h"
#include "Kismet/KismetSystemLibrary.h"
#include "Kismet2/BlueprintEditorUtils.h"
#include "Kismet2/KismetEditorUtilities.h"

namespace SchwartzFlow
{
using K2 = UEdGraphSchema_K2;

template <class T, class F>
T* Add(UEdGraph* Graph, int32 X, int32 Y, F Init)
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

bool Literal(UEdGraphNode* Node, FName PinName, const TCHAR* Value)
{
    UEdGraphPin* Pin = Node ? Node->FindPin(PinName, EGPD_Input) : nullptr;
    if (!Pin) return false;
    Pin->DefaultValue = Value;
    return true;
}
}

FString USchwartzFlowFixture::CreateFlowRules(UWorld* World)
{
    using namespace SchwartzFlow;
    if (!IsRunningCommandlet() ||
        FPlatformMisc::GetEnvironmentVariable(TEXT("SCHWARTZ_FLOW_FIXTURE")) != TEXT("1") ||
        !IsValid(World) || World->GetPackage()->GetName() != TEXT("/Game/Maps/FlowLab"))
        return TEXT("Only the explicit FlowLab generator may create a graph");

    ULevel* Level = World->PersistentLevel;
    auto* BP = Level ? Level->GetLevelScriptBlueprint() : nullptr;
    if (!BP || BP->UbergraphPages.Num() != 1 || !BP->UbergraphPages[0] || !BP->NewVariables.IsEmpty())
        return TEXT("Expected a fresh Level Blueprint");
    UEdGraph* Graph = BP->UbergraphPages[0];
    UK2Node_Event* Begin = nullptr;
    for (UEdGraphNode* Node : Graph->Nodes)
    {
        auto* Event = Cast<UK2Node_Event>(Node);
        if (!Event || Event->Pins.ContainsByPredicate([](const UEdGraphPin* Pin) { return Pin && Pin->HasAnyConnections(); }))
            return TEXT("Refusing to overwrite an existing event graph");
        if (Event->EventReference.GetMemberName() == TEXT("ReceiveBeginPlay")) Begin = Event;
    }

    const FName Armed(TEXT("bArmed")), Count(TEXT("PressCount"));
    FEdGraphPinType Flag, Number;
    Flag.PinCategory = K2::PC_Boolean;
    Number.PinCategory = K2::PC_Int;
    if (!FBlueprintEditorUtils::AddMemberVariable(BP, Armed, Flag, TEXT("false")) ||
        !FBlueprintEditorUtils::AddMemberVariable(BP, Count, Number, TEXT("0")))
        return TEXT("Failed to add FlowLab member variables");

    auto Call = [Graph](UClass* Owner, FName Name, int32 X, int32 Y) -> UK2Node_CallFunction*
    {
        UFunction* Fn = Owner->FindFunctionByName(Name);
        if (!Fn) return nullptr;
        return Add<UK2Node_CallFunction>(Graph, X, Y, [Fn](auto* Node) { Node->SetFromFunction(Fn); });
    };
    auto Print = [&Call](UEdGraphPin* Source, const TCHAR* Message, int32 X, int32 Y)
    {
        auto* Node = Call(UKismetSystemLibrary::StaticClass(), TEXT("PrintString"), X, Y);
        return Literal(Node, TEXT("InString"), Message) && Wire(Source, Node->FindPin(K2::PN_Execute));
    };

    // The delay belongs only to Then 0. Then 1 must print immediately.
    if (!Begin)
        Begin = Add<UK2Node_Event>(Graph, 0, 0, [](auto* Event) {
            Event->EventReference.SetExternalMember(TEXT("ReceiveBeginPlay"), AActor::StaticClass());
            Event->bOverrideFunction = true;
        });
    Begin->SetEnabledState(ENodeEnabledState::Enabled);
    auto* Sequence = Add<UK2Node_ExecutionSequence>(Graph, 300, 0, [](auto*) {});
    auto* Wait = Call(UKismetSystemLibrary::StaticClass(), TEXT("Delay"), 600, 0);
    if (!Literal(Wait, TEXT("Duration"), TEXT("1.0")) ||
        !Wire(Begin->FindPin(K2::PN_Then), Sequence->FindPin(K2::PN_Execute)) ||
        !Wire(Sequence->GetThenPinGivenIndex(0), Wait->FindPin(K2::PN_Execute)) ||
        !Print(Wait->FindPin(K2::PN_Then), TEXT("Later"), 960, 0) ||
        !Print(Sequence->GetThenPinGivenIndex(1), TEXT("Ready"), 600, 300))
        return TEXT("Failed to connect Sequence and Delay");

    auto* Key = Add<UK2Node_InputKey>(Graph, 0, 640, [](auto* N) { N->InputKey = EKeys::K; });
    auto* GetCount = Add<UK2Node_VariableGet>(Graph, 0, 900, [Count](auto* N) { N->VariableReference.SetSelfMember(Count); });
    auto* Sum = Call(UKismetMathLibrary::StaticClass(), TEXT("Add_IntInt"), 260, 900);
    auto* SetCount = Add<UK2Node_VariableSet>(Graph, 540, 640, [Count](auto* N) { N->VariableReference.SetSelfMember(Count); });
    auto* Branch = Add<UK2Node_IfThenElse>(Graph, 900, 640, [](auto*) {});
    auto* GetArmed = Add<UK2Node_VariableGet>(Graph, 660, 840, [Armed](auto* N) { N->VariableReference.SetSelfMember(Armed); });
    if (!Literal(Sum, TEXT("B"), TEXT("1")) ||
        !Wire(GetCount->GetValuePin(), Sum->FindPin(TEXT("A"))) ||
        !Wire(Sum->FindPin(K2::PN_ReturnValue), SetCount->FindPin(Count, EGPD_Input)) ||
        !Wire(Key->FindPin(TEXT("Pressed")), SetCount->FindPin(K2::PN_Execute)) ||
        !Wire(SetCount->FindPin(K2::PN_Then), Branch->FindPin(K2::PN_Execute)) ||
        !Wire(GetArmed->GetValuePin(), Branch->GetConditionPin()))
        return TEXT("Failed to connect PressCount increment or Branch");

    for (bool WasArmed : {true, false})
    {
        const int32 Y = WasArmed ? 640 : 940;
        auto* Set = Add<UK2Node_VariableSet>(Graph, 1200, Y, [Armed](auto* N) { N->VariableReference.SetSelfMember(Armed); });
        if (!Literal(Set, Armed, WasArmed ? TEXT("false") : TEXT("true")) ||
            !Wire(WasArmed ? Branch->FindPin(K2::PN_Then) : Branch->GetElsePin(), Set->FindPin(K2::PN_Execute)) ||
            !Print(Set->FindPin(K2::PN_Then), WasArmed ? TEXT("Off") : TEXT("On"), 1500, Y))
            return TEXT("Failed to connect toggle branch");
    }
    FBlueprintEditorUtils::MarkBlueprintAsStructurallyModified(BP);
    FKismetEditorUtilities::CompileBlueprint(BP);
    if (BP->Status == BS_Error) return TEXT("FlowLab Level Blueprint failed to compile");
    World->MarkPackageDirty();
    return {};
}
