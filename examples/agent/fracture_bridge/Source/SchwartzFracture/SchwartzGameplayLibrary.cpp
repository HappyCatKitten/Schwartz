#include "SchwartzGameplayLibrary.h"
#include "Components/PrimitiveComponent.h"
#include "Dom/JsonObject.h"
#include "EdGraph/EdGraph.h"
#include "EdGraph/EdGraphPin.h"
#include "EdGraphSchema_K2.h"
#include "Engine/Blueprint.h"
#include "Engine/LevelScriptActor.h"
#include "Engine/LevelScriptBlueprint.h"
#include "Engine/StaticMeshActor.h"
#include "Engine/TriggerBox.h"
#include "Engine/TriggerSphere.h"
#include "Engine/World.h"
#include "GameFramework/Pawn.h"
#include "InputCoreTypes.h"
#include "K2Node_ActorBoundEvent.h"
#include "K2Node_CallFunctionOnMember.h"
#include "K2Node_ComponentBoundEvent.h"
#include "K2Node_CustomEvent.h"
#include "K2Node_ExecutionSequence.h"
#include "K2Node_FunctionEntry.h"
#include "K2Node_FunctionResult.h"
#include "K2Node_Self.h"
#include "K2Node_IfThenElse.h"
#include "K2Node_InputKey.h"
#include "K2Node_Knot.h"
#include "K2Node_Literal.h"
#include "K2Node_VariableGet.h"
#include "K2Node_VariableSet.h"
#include "Kismet/GameplayStatics.h"
#include "Kismet/KismetMathLibrary.h"
#include "Kismet/KismetStringLibrary.h"
#include "Kismet/KismetSystemLibrary.h"
#include "Kismet2/BlueprintEditorUtils.h"
#include "Kismet2/KismetEditorUtilities.h"
#include "PhysicsEngine/RadialForceActor.h"
#include "PhysicsEngine/RadialForceComponent.h"
#include "Policies/CondensedJsonPrintPolicy.h"
#include "Serialization/JsonSerializer.h"
#include "UObject/UnrealType.h"

namespace
{
using Schema = UEdGraphSchema_K2;
using Values = TArray<TSharedPtr<FJsonValue>>;

// Reroutes carry no behaviour. Follow only unambiguous wires without
// executing any of the functions on the graph.
UEdGraphPin* Linked(UEdGraphPin* Pin)
{
    for (int32 N = 0; N < 64 && Pin && Pin->LinkedTo.Num() == 1; ++N)
    {
        UEdGraphPin* Other = Pin->LinkedTo[0];
        if (!Other || Other->bOrphanedPin || !IsValid(Other->GetOwningNode())) return nullptr;
        auto* Knot = Cast<UK2Node_Knot>(Other->GetOwningNode());
        if (!Knot) return Other;
        Pin = Other->Direction == EGPD_Input ? Knot->GetOutputPin() : Knot->GetInputPin();
    }
    return nullptr;
}

UObject* Member(UObject* Object, FName Name)
{
    if (!IsValid(Object)) return nullptr;
    auto* Property = FindFProperty<FObjectPropertyBase>(Object->GetClass(), Name);
    return Property ? Property->GetObjectPropertyValue_InContainer(Object) : nullptr;
}

UObject* Target(UEdGraphPin* Pin, AActor* Self, int32 Depth = 0)
{
    if (!Pin || Depth >= 4) return nullptr;
    if (Pin->LinkedTo.IsEmpty())
    {
        if (Pin->DefaultObject) return Pin->DefaultObject;
        return Pin->PinName == Schema::PN_Self ? Self : nullptr;
    }
    UEdGraphPin* Source = Linked(Pin);
    if (!Source) return nullptr;
    UEdGraphNode* Node = Source->GetOwningNode();
    if (Node->IsA<UK2Node_Self>()) return Self;
    if (auto* Literal = Cast<UK2Node_Literal>(Node))
        return Literal->GetObjectRef();
    if (auto* Getter = Cast<UK2Node_VariableGet>(Node))
    {
        if (Getter->GetValuePin() != Source) return nullptr;
        auto* OwnerPin = Getter->FindPin(Schema::PN_Self, EGPD_Input);
        UObject* Owner = !OwnerPin && Getter->VariableReference.IsSelfContext()
            ? Self : Target(OwnerPin, Self, Depth + 1);
        return Member(Owner, Getter->VariableReference.GetMemberName());
    }
    return nullptr;
}

bool ParseVector(UEdGraphPin* Pin, FVector& Result)
{
    if (!Pin) return false;
    TArray<FString> Parts;
    if (Pin->SubPins.Num())
    {
        for (auto* Child : Pin->SubPins)
        {
            if (!Child || Child->HasAnyConnections()) return false;
            Parts.Add(Child->DefaultValue);
        }
    }
    else
    {
        if (Result.InitFromString(Pin->DefaultValue)) return !Result.ContainsNaN();
        Pin->DefaultValue.ParseIntoArray(Parts, TEXT(","), false);
    }
    if (Parts.Num() != 3) return false;
    for (int32 I = 0; I < 3; ++I)
    {
        Parts[I].TrimStartAndEndInline();
        if (!LexTryParseString(Result[I], *Parts[I]) || !FMath::IsFinite(Result[I])) return false;
    }
    return true;
}

FString Action(UK2Node_CallFunction* Call, ULevel* Level, AActor* Self, FJsonObject& Out)
{
    UFunction* Fn = Call->GetTargetFunction();
    if (!Fn || !Fn->HasAnyFunctionFlags(FUNC_Native)) return TEXT("unresolved or scripted function");
    const auto Is = [Fn](UClass* Owner, FName Name) { return Fn == Owner->FindFunctionByName(Name); };
    const auto Value = [Call](FName Name) -> FString
    {
        const auto* Pin = Call->FindPin(Name, EGPD_Input);
        return Pin ? Pin->DefaultValue : FString();
    };
    for (auto* Pin : Call->Pins)
    {
        if (!Pin || Pin->Direction != EGPD_Input || Pin->PinName == Schema::PN_Self ||
            Pin->PinType.PinCategory == Schema::PC_Exec) continue;
        if (Pin->bOrphanedPin || Pin->HasAnyConnections())
            return FString::Printf(TEXT("dynamic or stale input %s.%s"), *Fn->GetName(), *Pin->PinName.ToString());
    }
    if (Is(UKismetSystemLibrary::StaticClass(), TEXT("PrintString")))
    {
        if (Value(TEXT("bPrintToScreen")).Equals(TEXT("false"), ESearchCase::IgnoreCase))
            return TEXT("log-only PrintString");
        Out.SetStringField(TEXT("kind"), TEXT("print_string"));
        Out.SetStringField(TEXT("text"), Value(TEXT("InString")));
        return {};
    }
    if (Is(UGameplayStatics::StaticClass(), TEXT("OpenLevel")))
    {
        const FString Name = Value(TEXT("LevelName"));
        if (Name.IsEmpty() || Name == TEXT("None") || !Value(TEXT("Options")).IsEmpty() ||
            Value(TEXT("bAbsolute")).Equals(TEXT("false"), ESearchCase::IgnoreCase))
            return TEXT("OpenLevel needs a literal destination and default travel options");
        Out.SetStringField(TEXT("kind"), TEXT("open_level"));
        Out.SetStringField(TEXT("level"), Name);
        return {};
    }

    const bool Fire = Is(URadialForceComponent::StaticClass(), TEXT("FireImpulse")) ||
                      Is(ARadialForceActor::StaticClass(), TEXT("FireImpulse"));
    const bool Add = Is(UPrimitiveComponent::StaticClass(), TEXT("AddImpulse"));
    const bool Simulate = Is(UPrimitiveComponent::StaticClass(), TEXT("SetSimulatePhysics"));
    if (!Fire && !Add && !Simulate) return TEXT("unsupported function ") + Fn->GetPathName();

    UObject* Object = Target(Call->FindPin(Schema::PN_Self, EGPD_Input), Self);
    if (auto* OnMember = Cast<UK2Node_CallFunctionOnMember>(Call))
        Object = Member(Object, OnMember->MemberVariableToCallOn.GetMemberName());
    if (auto* Launcher = Cast<ARadialForceActor>(Object)) Object = Launcher->GetForceComponent();
    auto* Component = Cast<UActorComponent>(Object);
    if (!IsValid(Component) || !IsValid(Component->GetOwner()) || Component->GetOwner()->GetLevel() != Level ||
        (Self && Self != Component->GetOwner()) ||
        (Fire ? !Component->IsA<URadialForceComponent>() : !Component->IsA<UPrimitiveComponent>()))
        return TEXT("expected a placed component in this level for ") + Fn->GetName();
    Out.SetStringField(TEXT("actor"), Component->GetOwner()->GetName());
    Out.SetStringField(TEXT("component"), Component->GetName());
    if (Fire)
    {
        Out.SetStringField(TEXT("kind"), TEXT("fire_impulse"));
    }
    else if (Add)
    {
        const FString Bone = Value(TEXT("BoneName"));
        FVector Force;
        if ((!Bone.IsEmpty() && Bone != TEXT("None")) || !ParseVector(Call->FindPin(TEXT("Impulse")), Force))
            return TEXT("AddImpulse needs a literal vector and no bone");
        Out.SetStringField(TEXT("kind"), TEXT("add_impulse"));
        Values XYZ;
        for (int32 I = 0; I < 3; ++I) XYZ.Add(MakeShared<FJsonValueNumber>(Force[I]));
        Out.SetArrayField(TEXT("impulse"), XYZ);
        Out.SetBoolField(TEXT("velocity_change"), Value(TEXT("bVelChange")).ToBool());
    }
    else
    {
        Out.SetStringField(TEXT("kind"), TEXT("set_simulate_physics"));
        Out.SetBoolField(TEXT("simulate"), Value(TEXT("bSimulate")).ToBool());
    }
    return {};
}

bool HasPlayerInput(const AActor* Actor)
{
    if (!Actor) return false;
    if (const auto* Pawn = Cast<APawn>(Actor)) return Pawn->AutoPossessPlayer == EAutoReceiveInput::Player0;
    return Actor->AutoReceiveInput == EAutoReceiveInput::Player0;
}

FString Start(UEdGraphNode* Node, UEdGraphPin* Output, ULevel* Level, AActor* Self, FJsonObject& Rule)
{
    if (auto* Key = Cast<UK2Node_InputKey>(Node))
    {
        if (Self && !HasPlayerInput(Self))
            return TEXT("keyboard input requires Auto Receive Input or pawn possession by Player 0");
        const FKey& K = Key->InputKey;
        if (Key->bAlt || Key->bControl || Key->bShift || Key->bCommand || !K.IsValid() ||
            K.IsGamepadKey() || K.IsMouseButton() || K.IsTouch() || K.IsAnalog())
            return TEXT("expected an unmodified keyboard key");
        if (Output->PinName != TEXT("Pressed") && Output->PinName != TEXT("Released"))
            return TEXT("unrecognized key edge");
        Rule.SetStringField(TEXT("event"), Output->PinName == TEXT("Pressed") ? TEXT("key_pressed") : TEXT("key_released"));
        Rule.SetStringField(TEXT("key"), K.ToString());
        Rule.SetBoolField(TEXT("consume_input"), Key->bConsumeInput);
        // Pawn and level script stack ordering differs from ordinary actors.
        if (Self && !Self->IsA<APawn>()) Rule.SetNumberField(TEXT("input_priority"), Self->InputPriority);
        return {};
    }
    if (auto* Bound = Cast<UK2Node_ComponentBoundEvent>(Node))
    {
        auto* Component = Cast<UPrimitiveComponent>(Member(Self, Bound->ComponentPropertyName));
        const FName Delegate = Bound->DelegatePropertyName;
        if (!IsValid(Component) || Component->GetOwner() != Self ||
            (Delegate != TEXT("OnComponentBeginOverlap") && Delegate != TEXT("OnComponentEndOverlap")))
            return TEXT("unsupported component binding ") + Delegate.ToString();
        Rule.SetStringField(TEXT("event"), Delegate == TEXT("OnComponentBeginOverlap") ? TEXT("begin_overlap") : TEXT("end_overlap"));
        Rule.SetStringField(TEXT("actor"), Self->GetName());
        Rule.SetStringField(TEXT("component"), Component->GetName());
        return {};
    }
    if (auto* Bound = Cast<UK2Node_ActorBoundEvent>(Node))
    {
        AActor* Owner = Bound->EventOwner;
        if (Self || !IsValid(Owner) || Owner->GetLevel() != Level || (!Owner->IsA<ATriggerBox>() && !Owner->IsA<ATriggerSphere>()))
            return TEXT("expected a placed trigger box or sphere");
        FName Delegate = Bound->DelegatePropertyName;
        if (Delegate != TEXT("OnActorBeginOverlap") && Delegate != TEXT("OnActorEndOverlap"))
            return TEXT("unsupported actor delegate ") + Delegate.ToString();
        Rule.SetStringField(TEXT("event"), Delegate == TEXT("OnActorBeginOverlap") ? TEXT("begin_overlap") : TEXT("end_overlap"));
        Rule.SetStringField(TEXT("actor"), Owner->GetName());
        return {};
    }
    if (auto* Event = Cast<UK2Node_Event>(Node))
    {
        if (Event->bOverrideFunction && Event->EventReference.GetMemberName() == TEXT("ReceiveBeginPlay"))
        {
            Rule.SetStringField(TEXT("event"), TEXT("begin_play"));
            return {};
        }
        const FName Name = Event->EventReference.GetMemberName();
        if (Self && Event->bOverrideFunction &&
            (Name == TEXT("ReceiveActorBeginOverlap") || Name == TEXT("ReceiveActorEndOverlap")))
        {
            Rule.SetStringField(TEXT("event"), Name == TEXT("ReceiveActorBeginOverlap") ? TEXT("begin_overlap") : TEXT("end_overlap"));
            Rule.SetStringField(TEXT("actor"), Self->GetName());
            return {};
        }
        return TEXT("unsupported event ") + Name.ToString();
    }
    return TEXT("unsupported graph entry ") + Node->GetClass()->GetName();
}

#include "SchwartzFlowReader.inl"

struct GraphReport
{
    ULevel* Level;
    Values Rules, Warnings, Variables, Actors;
    TSet<FString> Names;
    int32 ActionCount = 0;
    bool HasActorInput = false;

    void Read(UBlueprint* Blueprint, AActor* Owner)
    {
        const FString Prefix = Owner ? TEXT("Actor Blueprint ") + Owner->GetName() + TEXT(" ") : TEXT("Level Blueprint ");
        Values Unsupported, UnsupportedKeys;
        auto Warn = [&](const FString& Text)
        {
            auto Warning = MakeShared<FJsonValueString>(Prefix + Text);
            Warnings.Add(Warning);
            Unsupported.Add(Warning);
        };
        const bool Active = HasPlayerInput(Owner);
        if (Active)
        {
            HasActorInput = true;
            if (Owner->bBlockInput)
                Warn(TEXT("has Block Input enabled. Lower priority bindings may be suppressed."));
        }
        const int32 FirstRule = Rules.Num();
        int32 Events = 0;
        MemberTypes Types;
        if (Blueprint->Status == BS_Error)
            Warn(TEXT("has compile errors. No rules imported."));
        else if (Owner && (Owner->GetClass() != Blueprint->GeneratedClass ||
                 UBlueprint::GetBlueprintFromClass(Owner->GetClass()->GetSuperClass())))
            Warn(TEXT("unsupported inherited or stale actor class"));
        else if (Owner && (Owner->GetName().Len() > 256 || Owner->GetName().Contains(TEXT("."))))
            Warn(TEXT("invalid owner name"));
        else
        {
            Declarations(Blueprint, Owner, Types, Variables, Names, Warn);
            for (UEdGraph* Graph : Blueprint->UbergraphPages)
            {
                if (!IsValid(Graph)) continue;
                for (UEdGraphNode* Node : Graph->Nodes)
                {
                    if (!IsValid(Node) || Node->IsA<UK2Node_CustomEvent>()) continue;
                    if (Node->Pins.ContainsByPredicate([](const UEdGraphPin* P) {
                        return P && P->Direction == EGPD_Input && P->PinType.PinCategory == Schema::PC_Exec;
                    })) continue;
                    for (auto* Pin : Node->Pins)
                    {
                        if (!Pin || Pin->Direction != EGPD_Output || Pin->PinType.PinCategory != Schema::PC_Exec ||
                            Pin->LinkedTo.IsEmpty()) continue;
                        ++Events;
                        auto Rule = MakeShared<FJsonObject>();
                        FString Reason = Node->GetDesiredEnabledState() == ENodeEnabledState::Disabled
                            ? FString(TEXT("disabled event")) : Start(Node, Pin, Level, Owner, *Rule);
                        if (Reason.IsEmpty() && Rules.Num() >= 512) Reason = TEXT("limit of 512 rules reached");
                        if (Reason.IsEmpty())
                        {
                            Values Actions;
                            Flow Reader{Level, Blueprint, Owner, Types};
                            Reason = Reader.Walk(Pin, Actions);
                            if (Reason.IsEmpty() && ActionCount + Reader.ActionCount > 4096)
                                Reason = TEXT("limit of 4096 actions reached");
                            if (Reason.IsEmpty())
                            {
                                ActionCount += Reader.ActionCount;
                                if (Owner) Rule->SetStringField(TEXT("owner"), Owner->GetName());
                                Rule->SetArrayField(TEXT("actions"), Actions);
                                Rules.Add(MakeShared<FJsonValueObject>(Rule));
                            }
                        }
                        if (!Reason.IsEmpty())
                        {
                            // Even an untranslatable action chain may consume a key
                            // before a lower-priority mapped binding can see it.
                            if (Owner && Rule->HasField(TEXT("key")) && Rule->GetBoolField(TEXT("consume_input")))
                            {
                                auto Binding = MakeShared<FJsonObject>();
                                Binding->SetStringField(TEXT("key"), Rule->GetStringField(TEXT("key")));
                                Binding->SetBoolField(TEXT("consume_input"), true);
                                UnsupportedKeys.Add(MakeShared<FJsonValueObject>(Binding));
                            }
                            Warn(Graph->GetName() + TEXT("/") + Node->GetName() + TEXT(".") +
                                Pin->PinName.ToString() + TEXT(" skipped: ") + Reason);
                        }
                    }
                }
            }
        }
        if (Owner)
        {
            auto Row = MakeShared<FJsonObject>();
            Row->SetStringField(TEXT("name"), Owner->GetName());
            Row->SetStringField(TEXT("label"), Owner->GetActorLabel(false));
            Row->SetStringField(TEXT("class"), Owner->GetClass()->GetPathName());
            if (Active && Owner->bBlockInput) Row->SetBoolField(TEXT("block_input"), true);
            if (Active && !Owner->IsA<APawn>()) Row->SetNumberField(TEXT("input_priority"), Owner->InputPriority);
            Row->SetNumberField(TEXT("events"), Events);
            Row->SetNumberField(TEXT("imported"), Rules.Num() - FirstRule);
            Row->SetArrayField(TEXT("unsupported"), Unsupported);
            if (!UnsupportedKeys.IsEmpty()) Row->SetArrayField(TEXT("unsupported_keys"), UnsupportedKeys);
            Actors.Add(MakeShared<FJsonValueObject>(Row));
        }
    }
};
}

FString USchwartzGameplayLibrary::ReadLevelRules(UWorld* World)
{
    ULevel* Level = IsValid(World) ? World->PersistentLevel.Get() : nullptr;
    GraphReport Report;
    Report.Level = Level;
    if (!Level)
        Report.Warnings.Add(MakeShared<FJsonValueString>(TEXT("Level Blueprint inspection skipped. Missing persistent level.")));
    else
    {
        // bDontCreate is essential here. Reading a map never creates a Blueprint.
        if (auto* Blueprint = Level->GetLevelScriptBlueprint(true)) Report.Read(Blueprint, nullptr);
        for (AActor* Actor : Level->Actors)
        {
            if (!IsValid(Actor) || Actor->IsA<ALevelScriptActor>() || Actor->IsEditorOnly() ||
                Actor->IsTemplate() || Actor->IsChildActor() || Actor->HasAnyFlags(RF_Transient)) continue;
            if (auto* Blueprint = UBlueprint::GetBlueprintFromClass(Actor->GetClass())) Report.Read(Blueprint, Actor);
        }
    }
    // Older level-only imports have no competing actor bindings.
    if (!Report.HasActorInput)
        for (const auto& Rule : Report.Rules) Rule->AsObject()->RemoveField(TEXT("consume_input"));
    TSharedRef<FJsonObject> Data = MakeShared<FJsonObject>();
    Data->SetArrayField(TEXT("rules"), Report.Rules);
    Data->SetArrayField(TEXT("variables"), Report.Variables);
    Data->SetArrayField(TEXT("warnings"), Report.Warnings);
    Data->SetArrayField(TEXT("actors"), Report.Actors);
    FString Result;
    auto Writer = TJsonWriterFactory<TCHAR, TCondensedJsonPrintPolicy<TCHAR>>::Create(&Result);
    FJsonSerializer::Serialize(Data, Writer);
    return Result;
}

namespace
{
// Only the fixture writer below creates nodes. The reader has no graph mutation path.
template <typename T, typename F>
T* Place(UEdGraph* Graph, int32 X, int32 Y, F Init)
{
    FGraphNodeCreator<T> Creator(*Graph);
    T* Node = Creator.CreateNode(false);
    Node->NodePosX = X;
    Node->NodePosY = Y;
    Init(Node);
    Creator.Finalize();
    return Node;
}

bool Connect(UEdGraphPin* From, UEdGraphPin* To)
{
    if (!From || !To) return false;
    return GetDefault<Schema>()->TryCreateConnection(From, To);
}
}

FString USchwartzGameplayLibrary::CreateDemoRules(UWorld* World, AActor* Trigger, AActor* Launcher, AActor* Ball)
{
    if (!IsRunningCommandlet() ||
        FPlatformMisc::GetEnvironmentVariable(TEXT("SCHWARTZ_DEMO_GAMEPLAY")) != TEXT("1") ||
        !IsValid(World) || World->GetPackage()->GetName() != TEXT("/Game/Maps/CollisionLab") ||
        !IsValid(Trigger) || !Trigger->IsA<ATriggerBox>() || !IsValid(Launcher) ||
        !Launcher->IsA<ARadialForceActor>() || !IsValid(Ball) || !Ball->IsA<AStaticMeshActor>())
        return TEXT("Only the explicit CollisionLab --gameplay generator can add these nodes");
    ULevel* Level = World->PersistentLevel;
    if (!Level || Trigger->GetLevel() != Level || Launcher->GetLevel() != Level || Ball->GetLevel() != Level)
        return TEXT("Fixture actors must be in the persistent level");
    auto* BP = Level->GetLevelScriptBlueprint();
    if (!BP || BP->UbergraphPages.Num() != 1 || !BP->UbergraphPages[0])
        return TEXT("Expected one new Level Blueprint event graph");
    UEdGraph* Graph = BP->UbergraphPages[0];
    UK2Node_Event* Begin = nullptr;
    for (UEdGraphNode* Node : Graph->Nodes)
    {
        auto* Event = Cast<UK2Node_Event>(Node);
        if (!Event || Event->Pins.ContainsByPredicate([](const UEdGraphPin* Pin) { return Pin && Pin->HasAnyConnections(); }))
            return TEXT("Refusing to overwrite an existing event graph");
        if (Event->EventReference.GetMemberName() == TEXT("ReceiveBeginPlay")) Begin = Event;
    }
    if (!Begin)
        Begin = Place<UK2Node_Event>(Graph, 0, 0, [](auto* Event) {
            Event->EventReference.SetExternalMember(TEXT("ReceiveBeginPlay"), AActor::StaticClass());
            Event->bOverrideFunction = true;
        });
    Begin->SetEnabledState(ENodeEnabledState::Enabled);

    auto Call = [Graph](UEdGraphPin* Source, UClass* Type, FName Name, int32 X, int32 Y) -> UK2Node_CallFunction*
    {
        UFunction* Fn = Type->FindFunctionByName(Name);
        if (!Fn || !Source) return nullptr;
        auto* Node = Place<UK2Node_CallFunction>(Graph, X, Y, [Fn](auto* N) { N->SetFromFunction(Fn); });
        return Connect(Source, Node->FindPin(Schema::PN_Execute)) ? Node : nullptr;
    };
    auto Print = [&Call](UEdGraphNode* From, const TCHAR* Text, int32 X, int32 Y)
    {
        auto* Node = Call(From->FindPin(Schema::PN_Then), UKismetSystemLibrary::StaticClass(), TEXT("PrintString"), X, Y);
        UEdGraphPin* Value = Node ? Node->FindPin(TEXT("InString")) : nullptr;
        if (!Value) return false;
        Value->DefaultValue = Text;
        return true;
    };
    auto Key = [Graph](FKey Input, int32 Y)
    {
        auto* Node = Place<UK2Node_InputKey>(Graph, 0, Y, [Input](auto* N) { N->InputKey = Input; });
        return Node->FindPin(TEXT("Pressed"));
    };
    auto Attach = [Graph](UK2Node_CallFunction* Node, AActor* Actor, FName Component, int32 Y)
    {
        auto* Property = FindFProperty<FObjectPropertyBase>(Actor->GetClass(), Component);
        if (!Node || !Property) return false;
        auto* Ref = Place<UK2Node_Literal>(Graph, 0, Y, [Actor](auto* N) { N->SetObjectRef(Actor); });
        auto* Get = Place<UK2Node_VariableGet>(Graph, 260, Y, [Actor, Property](auto* N) {
            N->SetFromProperty(Property, false, Actor->GetClass());
        });
        return Connect(Ref->GetValuePin(), Get->FindPin(Schema::PN_Self)) &&
               Connect(Get->GetValuePin(), Node->FindPin(Schema::PN_Self));
    };

    if (!Print(Begin, TEXT("CollisionLab ready"), 540, 0))
        return TEXT("Failed to connect BeginPlay");
    for (int32 I = 0; I < 2; ++I)
    {
        FName Name = I == 0 ? TEXT("OnActorBeginOverlap") : TEXT("OnActorEndOverlap");
        auto* Delegate = FindFProperty<FMulticastDelegateProperty>(Trigger->GetClass(), Name);
        if (!Delegate) return TEXT("Missing trigger overlap delegate");
        const int32 Y = 330 * (I + 1);
        auto* Event = Place<UK2Node_ActorBoundEvent>(Graph, 0, Y, [Trigger, Delegate](auto* N) {
            N->InitializeActorBoundEventParams(Trigger, Delegate);
        });
        if (!Print(Event, I == 0 ? TEXT("Trigger entered") : TEXT("Trigger exited"), 540, Y))
            return TEXT("Failed to connect overlap");
    }

    auto* Fire = Call(Key(EKeys::E, 990), URadialForceComponent::StaticClass(), TEXT("FireImpulse"), 540, 990);
    if (!Attach(Fire, Launcher, TEXT("ForceComponent"), 1160) ||
        !Print(Fire, TEXT("Launcher fired"), 910, 990))
        return TEXT("Failed to connect FireImpulse");
    auto* Add = Call(Key(EKeys::I, 1320), UPrimitiveComponent::StaticClass(), TEXT("AddImpulse"), 540, 1320);
    if (!Attach(Add, Ball, TEXT("StaticMeshComponent"), 1490) ||
        !Add->FindPin(TEXT("Impulse")) || !Add->FindPin(TEXT("bVelChange")))
        return TEXT("Failed to connect AddImpulse");
    Add->FindPin(TEXT("Impulse"))->DefaultValue = TEXT("0,0,500");
    Add->FindPin(TEXT("bVelChange"))->DefaultValue = TEXT("true");

    auto* Open = Call(Key(EKeys::N, 1650), UGameplayStatics::StaticClass(), TEXT("OpenLevel"), 540, 1650);
    if (!Open || !Open->FindPin(TEXT("LevelName"))) return TEXT("Failed to connect OpenLevel");
    Open->FindPin(TEXT("LevelName"))->DefaultValue = TEXT("NextLab");
    auto* Toggle = Place<UK2Node_InputKey>(Graph, 0, 1980, [](auto* N) { N->InputKey = EKeys::K; });
    for (int32 I = 0; I < 2; ++I)
    {
        const int32 Y = 1980 + I * 330;
        auto* Edge = Toggle->FindPin(I == 0 ? TEXT("Pressed") : TEXT("Released"));
        auto* Sim = Call(Edge, UPrimitiveComponent::StaticClass(), TEXT("SetSimulatePhysics"), 540, Y);
        if (!Attach(Sim, Ball, TEXT("StaticMeshComponent"), Y + 170) || !Sim->FindPin(TEXT("bSimulate")))
            return TEXT("Failed to connect SetSimulatePhysics");
        Sim->FindPin(TEXT("bSimulate"))->DefaultValue = I == 0 ? TEXT("false") : TEXT("true");
    }
    FBlueprintEditorUtils::MarkBlueprintAsStructurallyModified(BP);
    FKismetEditorUtilities::CompileBlueprint(BP);
    if (BP->Status == BS_Error) return TEXT("Demo Level Blueprint failed to compile");
    World->MarkPackageDirty();
    return {};
}
