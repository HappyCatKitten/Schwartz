#include "SchwartzInputLibrary.h"

#include "Dom/JsonObject.h"
#include "EdGraph/EdGraph.h"
#include "EdGraph/EdGraphPin.h"
#include "EdGraphSchema_K2.h"
#include "Engine/Blueprint.h"
#include "K2Node_CallFunction.h"
#include "K2Node_Event.h"
#include "K2Node_FunctionEntry.h"
#include "Policies/CondensedJsonPrintPolicy.h"
#include "Serialization/JsonSerializer.h"
#include "UObject/UnrealType.h"

FString USchwartzInputLibrary::ReadInputGraph(UClass* OwnerClass)
{
    // Keep this plugin usable on projects with Enhanced Input disabled. Inspect
    // reflected references without loading, casting or running plugin classes.
    TArray<TSharedPtr<FJsonValue>> Rows;
    UBlueprint* BP = OwnerClass ? Cast<UBlueprint>(OwnerClass->ClassGeneratedBy) : nullptr;
    if (!IsValid(BP) || BP->Status == BS_Error) return TEXT("[]");
    TArray<UEdGraph*> Pages;
    for (UEdGraph* Page : BP->UbergraphPages) Pages.Add(Page);
    for (UEdGraph* Page : BP->FunctionGraphs) Pages.Add(Page);
    int32 EdgeCount = 0;
    for (UEdGraph* Graph : Pages)
    {
        if (!IsValid(Graph)) continue;
        for (UEdGraphNode* Node : Graph->Nodes)
        {
            if (!IsValid(Node) || Node->GetDesiredEnabledState() == ENodeEnabledState::Disabled) continue;
            if (Rows.Num() >= 4096) return TEXT("null");
            auto Row = MakeShared<FJsonObject>();
            Row->SetStringField(TEXT("id"), Node->GetPathName(BP));
            Row->SetStringField(TEXT("graph"), Graph->GetName());
            Row->SetStringField(TEXT("kind"), Node->GetClass()->GetName());
            if (auto* Event = Cast<UK2Node_Event>(Node))
                Row->SetStringField(TEXT("event"), Event->EventReference.GetMemberName().ToString());
            if (auto* Call = Cast<UK2Node_CallFunction>(Node))
            {
                if (UFunction* Function = Call->GetTargetFunction())
                {
                    Row->SetStringField(TEXT("call"), Function->GetName());
                    Row->SetStringField(TEXT("owner"), Function->GetOuterUClass()->GetPathName());
                }
            }
            if (Node->GetClass()->GetName() == TEXT("K2Node_EnhancedInputAction"))
            {
                auto* Ref = FindFProperty<FObjectPropertyBase>(Node->GetClass(), TEXT("InputAction"));
                UObject* Action = Ref ? Ref->GetObjectPropertyValue_InContainer(Node) : nullptr;
                if (IsValid(Action)) Row->SetStringField(TEXT("action"), Action->GetPathName());
            }
            TArray<TSharedPtr<FJsonValue>> Links;
            for (UEdGraphPin* Pin : Node->Pins)
            {
                if (!Pin || Pin->bOrphanedPin) continue;
                if (Pin->Direction == EGPD_Input)
                {
                    if (Pin->PinName == TEXT("MappingContext") && !Pin->HasAnyConnections() && Pin->DefaultObject)
                        Row->SetStringField(TEXT("context"), Pin->DefaultObject->GetPathName());
                    continue;
                }
                for (auto* Other : Pin->LinkedTo)
                {
                    if (!Other || Other->bOrphanedPin || !Other->GetOwningNode()) continue;
                    if (++EdgeCount > 16384) return TEXT("null");
                    auto Link = MakeShared<FJsonObject>();
                    Link->SetStringField(TEXT("from"), Pin->PinName.ToString());
                    Link->SetStringField(TEXT("to"), Other->GetOwningNode()->GetPathName(BP));
                    Link->SetStringField(TEXT("pin"), Other->PinName.ToString());
                    Link->SetBoolField(TEXT("exec"), Pin->PinType.PinCategory == UEdGraphSchema_K2::PC_Exec);
                    Links.Add(MakeShared<FJsonValueObject>(Link));
                }
            }
            Row->SetArrayField(TEXT("links"), Links);
            Rows.Add(MakeShared<FJsonValueObject>(Row));
        }
    }
    FString Result;
    auto Writer = TJsonWriterFactory<TCHAR, TCondensedJsonPrintPolicy<TCHAR>>::Create(&Result);
    FJsonSerializer::Serialize(Rows, Writer);
    return Result;
}
