#include "SchwartzPulseFixture.h"

#include "EdGraph/EdGraph.h"
#include "EdGraph/EdGraphPin.h"
#include "EdGraphSchema_K2.h"
#include "Engine/LevelScriptBlueprint.h"
#include "Engine/TriggerBox.h"
#include "Engine/World.h"
#include "InputCoreTypes.h"
#include "K2Node_ActorBoundEvent.h"
#include "K2Node_CallFunction.h"
#include "K2Node_IfThenElse.h"
#include "K2Node_InputKey.h"
#include "K2Node_VariableGet.h"
#include "K2Node_VariableSet.h"
#include "Kismet/GameplayStatics.h"
#include "Kismet/KismetSystemLibrary.h"
#include "Kismet2/BlueprintEditorUtils.h"
#include "Kismet2/KismetEditorUtilities.h"
#include "UObject/UnrealType.h"

namespace SchwartzPulse
{
using K2 = UEdGraphSchema_K2;

struct Circuit
{
    UEdGraph* Graph;

    template <class T, class F>
    T* Add(int32 X, int32 Y, F Init)
    {
        FGraphNodeCreator<T> Creator(*Graph);
        T* Node = Creator.CreateNode(false);
        Node->NodePosX = X;
        Node->NodePosY = Y;
        Init(Node);
        Creator.Finalize();
        return Node;
    }

    bool Wire(UEdGraphPin* From, UEdGraphPin* To)
    {
        return From && To && GetDefault<K2>()->TryCreateConnection(From, To);
    }

    UEdGraphPin* Key(FKey Input, int32 Y)
    {
        auto* Event = Add<UK2Node_InputKey>(0, Y, [Input](auto* N) { N->InputKey = Input; });
        return Event->FindPin(TEXT("Pressed"));
    }

    UEdGraphPin* Overlap(ATriggerBox* Gate, FName Name, int32 Y)
    {
        auto* Delegate = FindFProperty<FMulticastDelegateProperty>(Gate->GetClass(), Name);
        if (!Delegate) return nullptr;
        auto* Event = Add<UK2Node_ActorBoundEvent>(0, Y, [Gate, Delegate](auto* N) {
            N->InitializeActorBoundEventParams(Gate, Delegate);
        });
        return Event->FindPin(K2::PN_Then);
    }

    UEdGraphPin* Assign(UEdGraphPin* From, FName Name, bool State, int32 X, int32 Y)
    {
        auto* Set = Add<UK2Node_VariableSet>(X, Y, [Name](auto* N) { N->VariableReference.SetSelfMember(Name); });
        auto* Value = Set->FindPin(Name, EGPD_Input);
        if (!Value || !Wire(From, Set->FindPin(K2::PN_Execute))) return nullptr;
        Value->DefaultValue = State ? TEXT("true") : TEXT("false");
        return Set->FindPin(K2::PN_Then);
    }

    UK2Node_IfThenElse* Test(UEdGraphPin* From, FName Name, int32 X, int32 Y)
    {
        auto* Branch = Add<UK2Node_IfThenElse>(X, Y, [](auto*) {});
        auto* Get = Add<UK2Node_VariableGet>(X - 200, Y + 150, [Name](auto* N) {
            N->VariableReference.SetSelfMember(Name);
        });
        if (!Wire(From, Branch->FindPin(K2::PN_Execute)) || !Wire(Get->GetValuePin(), Branch->GetConditionPin()))
            return nullptr;
        return Branch;
    }

    bool Call(UEdGraphPin* From, UClass* Type, FName Name, FName Parameter, const TCHAR* Text, int32 X, int32 Y)
    {
        auto* Fn = Type->FindFunctionByName(Name);
        if (!Fn || !From) return false;
        auto* Node = Add<UK2Node_CallFunction>(X, Y, [Fn](auto* N) { N->SetFromFunction(Fn); });
        auto* Pin = Node->FindPin(Parameter, EGPD_Input);
        if (!Pin || !Wire(From, Node->FindPin(K2::PN_Execute))) return false;
        Pin->DefaultValue = Text;
        return true;
    }

    bool Print(UEdGraphPin* From, const TCHAR* Text, int32 X, int32 Y)
    {
        return Call(From, UKismetSystemLibrary::StaticClass(), TEXT("PrintString"), TEXT("InString"), Text, X, Y);
    }
};
}

FString USchwartzPulseFixture::CreatePulseLock(UWorld* World, ATriggerBox* Gate)
{
    using namespace SchwartzPulse;
    if (!IsRunningCommandlet() ||
        FPlatformMisc::GetEnvironmentVariable(TEXT("SCHWARTZ_PULSE_FIXTURE")) != TEXT("1") ||
        !IsValid(World) || World->GetPackage()->GetName() != TEXT("/Game/Maps/PulseLock") ||
        !IsValid(Gate) || !World->PersistentLevel || Gate->GetLevel() != World->PersistentLevel)
        return TEXT("Only the PulseLock fixture generator can write this graph");

    ULevelScriptBlueprint* BP = World->PersistentLevel->GetLevelScriptBlueprint();
    if (!BP || BP->UbergraphPages.Num() != 1 || !BP->UbergraphPages[0] || !BP->NewVariables.IsEmpty())
        return TEXT("Expected a fresh PulseLock Level Blueprint");
    Circuit C{BP->UbergraphPages[0]};
    UK2Node_Event* Begin = nullptr;
    for (UEdGraphNode* Node : C.Graph->Nodes)
    {
        auto* Event = Cast<UK2Node_Event>(Node);
        if (!Event || Event->Pins.ContainsByPredicate([](const UEdGraphPin* Pin) { return Pin && Pin->HasAnyConnections(); }))
            return TEXT("Refusing to overwrite an existing event graph");
        if (Event->EventReference.GetMemberName() == TEXT("ReceiveBeginPlay")) Begin = Event;
    }

    const FName InGate(TEXT("InGate")), Finished(TEXT("Finished"));
    FEdGraphPinType Flag;
    Flag.PinCategory = K2::PC_Boolean;
    if (!FBlueprintEditorUtils::AddMemberVariable(BP, InGate, Flag, TEXT("false")) ||
        !FBlueprintEditorUtils::AddMemberVariable(BP, Finished, Flag, TEXT("false")))
        return TEXT("Failed to declare PulseLock state");

    if (!Begin)
        Begin = C.Add<UK2Node_Event>(0, 0, [](auto* N) {
            N->EventReference.SetExternalMember(TEXT("ReceiveBeginPlay"), AActor::StaticClass());
            N->bOverrideFunction = true;
        });
    Begin->SetEnabledState(ENodeEnabledState::Enabled);
    if (!C.Print(Begin->FindPin(K2::PN_Then), TEXT("J launch · K lock · R restart"), 440, 0))
        return TEXT("Failed to wire launch instructions");

    // A second pass through the gate must never replace a completed result.
    auto* Enter = C.Overlap(Gate, TEXT("OnActorBeginOverlap"), 350);
    auto* Prompt = C.Test(C.Assign(Enter, InGate, true, 450, 350), Finished, 820, 350);
    auto* Leave = C.Overlap(Gate, TEXT("OnActorEndOverlap"), 740);
    if (!Prompt || !C.Print(Prompt->GetElsePin(), TEXT("Lock now · K"), 1150, 350) ||
        !C.Assign(Leave, InGate, false, 450, 740))
        return TEXT("Failed to wire gate overlaps");

    // The first K press ends the round, even if it came before launch.
    auto* Attempt = C.Test(C.Key(EKeys::K, 1100), Finished, 440, 1100);
    if (!Attempt) return TEXT("Failed to wire the lock key");
    auto* Judge = C.Test(C.Assign(Attempt->GetElsePin(), Finished, true, 750, 1100), InGate, 1090, 1100);
    if (!Judge || !C.Print(Judge->FindPin(K2::PN_Then), TEXT("Locked"), 1420, 1100) ||
        !C.Print(Judge->GetElsePin(), TEXT("Missed"), 1420, 1400))
        return TEXT("Failed to wire the lock result");
    if (!C.Call(C.Key(EKeys::R, 1760), UGameplayStatics::StaticClass(), TEXT("OpenLevel"),
                TEXT("LevelName"), TEXT("PulseLock"), 440, 1760))
        return TEXT("Failed to wire the restart key");

    FBlueprintEditorUtils::MarkBlueprintAsStructurallyModified(BP);
    FKismetEditorUtilities::CompileBlueprint(BP);
    if (BP->Status == BS_Error) return TEXT("PulseLock Level Blueprint failed to compile");
    World->MarkPackageDirty();
    return {};
}
