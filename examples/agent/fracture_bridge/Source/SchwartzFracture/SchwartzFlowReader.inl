// The generated class owns the authoritative defaults. Export plain scalar
// members declared on this Blueprint only, never locals or replicated state.
using JsonValue = TSharedPtr<FJsonValue>;
using MemberTypes = TMap<FName, FString>;

JsonValue RealNumber(double Value)
{
    if (!FMath::IsFinite(Value)) return nullptr;
    // Keep an integral real distinguishable from an int in the offline parser.
    FString Number = FString::Printf(TEXT("%.17g"), Value);
    if (!Number.Contains(TEXT(".")) && !Number.Contains(TEXT("e"))) Number += TEXT(".0");
    return MakeShared<FJsonValueNumberString>(MoveTemp(Number));
}

FString ScalarType(const FEdGraphPinType& Type)
{
    if (Type.IsContainer()) return {};
    const FName Category = Type.PinCategory;
    if (Category == Schema::PC_Int && Type.PinSubCategory.IsNone()) return TEXT("int");
    if (Category == Schema::PC_Boolean) return TEXT("bool");
    if (Category == Schema::PC_String) return TEXT("string");
    if (Category == Schema::PC_Real || Category == Schema::PC_Float || Category == Schema::PC_Double)
        return TEXT("float");
    return {};
}

JsonValue InitialValue(FProperty* Property, const UObject* Defaults)
{
    if (const auto* P = CastField<FBoolProperty>(Property))
        return MakeShared<FJsonValueBoolean>(P->GetPropertyValue_InContainer(Defaults));
    if (const auto* P = CastField<FIntProperty>(Property))
        return MakeShared<FJsonValueNumber>(P->GetPropertyValue_InContainer(Defaults));
    if (const auto* P = CastField<FFloatProperty>(Property))
        return RealNumber(P->GetPropertyValue_InContainer(Defaults));
    if (const auto* P = CastField<FDoubleProperty>(Property))
        return RealNumber(P->GetPropertyValue_InContainer(Defaults));
    if (const auto* P = CastField<FStrProperty>(Property))
        return MakeShared<FJsonValueString>(P->GetPropertyValue_InContainer(Defaults));
    return nullptr;
}

void Declarations(ULevelScriptBlueprint* BP, MemberTypes& Types, Values& Variables, Values& Warnings)
{
    UClass* Class = BP->GeneratedClass;
    const UObject* Defaults = Class ? Class->GetDefaultObject(false) : nullptr;
    for (const FBPVariableDescription& Variable : BP->NewVariables)
    {
        const FName Name = Variable.VarName;
        const FString Type = ScalarType(Variable.VarType);
        auto* Property = Defaults ? Class->FindPropertyByName(Name) : nullptr;
        JsonValue Value;
        if (!Type.IsEmpty() && Property && Property->GetOwnerClass() == Class && Property->ArrayDim == 1 &&
            !Property->HasAnyPropertyFlags(CPF_Net | CPF_RepNotify | CPF_EditorOnly))
            Value = InitialValue(Property, Defaults);
        if (!Value || Types.Num() >= 256 || Name.ToString().Len() > 128 ||
            (Value->Type == EJson::String && Value->AsString().Len() > 2048))
        {
            Warnings.Add(MakeShared<FJsonValueString>(TEXT("Level Blueprint skipped unsupported member ") + Name.ToString()));
            continue;
        }
        Types.Add(Name, Type);
        auto Row = MakeShared<FJsonObject>();
        Row->SetStringField(TEXT("name"), Name.ToString());
        Row->SetStringField(TEXT("type"), Type);
        Row->SetField(TEXT("value"), Value);
        Variables.Add(MakeShared<FJsonValueObject>(Row));
    }
}

JsonValue LiteralValue(const UEdGraphPin* Pin)
{
    const FString Type = ScalarType(Pin->PinType);
    const FString& Text = Pin->DefaultValue;
    if (Type == TEXT("string") && Text.Len() <= 2048) return MakeShared<FJsonValueString>(Text);
    if (Type == TEXT("bool"))
    {
        if (Text.IsEmpty() || Text.Equals(TEXT("false"), ESearchCase::IgnoreCase)) return MakeShared<FJsonValueBoolean>(false);
        if (Text.Equals(TEXT("true"), ESearchCase::IgnoreCase)) return MakeShared<FJsonValueBoolean>(true);
    }
    if (Type == TEXT("int"))
    {
        TCHAR* End = nullptr;
        const int64 Value = FCString::Strtoi64(*Text, &End, 10);
        if (Text.IsEmpty() || (End != *Text && *End == 0 && Value >= MIN_int32 && Value <= MAX_int32))
            return MakeShared<FJsonValueNumber>(static_cast<int32>(Value));
    }
    if (Type == TEXT("float"))
    {
        double Value = 0.;
        if (Text.IsEmpty() || LexTryParseString(Value, *Text)) return RealNumber(Value);
    }
    return nullptr;
}

// Match only specific pure methods of built-in native libraries. No user
// function is invoked in order to discover a value or its type.
FString OperatorName(UFunction* Function)
{
    if (!Function || !Function->HasAllFunctionFlags(FUNC_Native | FUNC_BlueprintPure)) return {};
    UClass* Class = Function->GetOuterUClass();
    const FString Name = Function->GetName();
    if (Class == UKismetStringLibrary::StaticClass())
    {
        if (Name == TEXT("EqualEqual_StrStr")) return TEXT("eq");
        if (Name == TEXT("NotEqual_StrStr")) return TEXT("ne");
        return {};
    }
    if (Class != UKismetMathLibrary::StaticClass()) return {};
    if (Name == TEXT("Not_PreBool")) return TEXT("not");
    if (Name == TEXT("BooleanAND")) return TEXT("and");
    if (Name == TEXT("BooleanOR")) return TEXT("or");
    FString Prefix, Suffix;
    if (!Name.Split(TEXT("_"), &Prefix, &Suffix)) return {};
    if (Suffix != TEXT("IntInt") && Suffix != TEXT("DoubleDouble") && Suffix != TEXT("BoolBool")) return {};
    if (Prefix == TEXT("EqualEqual")) return TEXT("eq");
    if (Prefix == TEXT("NotEqual")) return TEXT("ne");
    if (Prefix == TEXT("Less")) return TEXT("lt");
    if (Prefix == TEXT("LessEqual")) return TEXT("le");
    if (Prefix == TEXT("Greater")) return TEXT("gt");
    if (Prefix == TEXT("GreaterEqual")) return TEXT("ge");
    if (Prefix == TEXT("Add")) return TEXT("add");
    if (Prefix == TEXT("Subtract")) return TEXT("sub");
    if (Prefix == TEXT("Multiply")) return TEXT("mul");
    return {};
}

struct Flow
{
    ULevel* Level;
    const MemberTypes& Types;
    int32 ActionCount = 0;
    int32 Terms = 0;

    FName Variable(UK2Node_Variable* Node) const
    {
        const auto& Ref = Node->VariableReference;
        const auto* Self = Node->FindPin(Schema::PN_Self, EGPD_Input);
        if (!Ref.IsSelfContext() || Ref.IsLocalScope() || (Self && Self->HasAnyConnections())) return NAME_None;
        return Types.Contains(Ref.GetMemberName()) ? Ref.GetMemberName() : NAME_None;
    }

    FString Expression(UEdGraphPin* Pin, JsonValue& Result, int32 Depth = 0, TSet<UEdGraphNode*> Path = {})
    {
        if (!Pin || Pin->bOrphanedPin || ScalarType(Pin->PinType).IsEmpty()) return TEXT("unsupported scalar input");
        if (Depth > 16 || ++Terms > 256) return TEXT("expression nesting or size limit exceeded");
        if (Pin->LinkedTo.IsEmpty())
        {
            Result = LiteralValue(Pin);
            if (!Result) return TEXT("invalid literal ") + Pin->PinName.ToString();
            return {};
        }
        auto* Source = Linked(Pin);
        if (!Source || Source->Direction != EGPD_Output ||
            ScalarType(Source->PinType) != ScalarType(Pin->PinType)) return TEXT("broken or coercing data link");
        auto* Node = Source->GetOwningNode();
        if (Path.Contains(Node)) return TEXT("cycle in data links");
        if (Node->GetDesiredEnabledState() == ENodeEnabledState::Disabled) return TEXT("disabled expression");
        Path.Add(Node);
        auto Object = MakeShared<FJsonObject>();
        if (auto* Get = Cast<UK2Node_VariableGet>(Node))
        {
            const FName Name = Variable(Get);
            if (Name.IsNone() || Name != Source->PinName || Types.FindRef(Name) != ScalarType(Source->PinType))
                return TEXT("unresolved level member ") + Source->PinName.ToString();
            Object->SetStringField(TEXT("get"), Name.ToString());
        }
        else
        {
            auto* Call = Cast<UK2Node_CallFunction>(Node);
            const FString Op = Call ? OperatorName(Call->GetTargetFunction()) : FString();
            if (Op.IsEmpty() || Source->PinName != Schema::PN_ReturnValue)
                return TEXT("unsupported expression ") + Node->GetName();
            Values Args;
            for (auto* Arg : Node->Pins)
            {
                if (!Arg || Arg->Direction != EGPD_Input || Arg->PinName == Schema::PN_Self) continue;
                JsonValue Value;
                FString Error = Expression(Arg, Value, Depth + 1, Path);
                if (!Error.IsEmpty()) return Error;
                Args.Add(Value);
            }
            const bool Many = Op == TEXT("and") || Op == TEXT("or") || Op == TEXT("add") || Op == TEXT("mul");
            if (Many ? (Args.Num() < 2 || Args.Num() > 64) : Args.Num() != (Op == TEXT("not") ? 1 : 2))
                return TEXT("unexpected operand count on ") + Node->GetName();
            Object->SetStringField(TEXT("op"), Op);
            Object->SetArrayField(TEXT("args"), Args);
        }
        Result = MakeShared<FJsonValueObject>(Object);
        return {};
    }

    // Path is local to a single execution arm. A downstream node may be
    // shared by two arms, but may never lead back into its own ancestors.
    FString Walk(UEdGraphPin* Pin, Values& Actions, int32 Depth = 0, TSet<UEdGraphNode*> Path = {})
    {
        if (Depth > 16) return TEXT("control nesting limit exceeded");
        while (Pin && Pin->LinkedTo.Num())
        {
            if (Pin->bOrphanedPin) return TEXT("orphaned execution pin");
            UEdGraphPin* Input = Linked(Pin);
            if (!Input || Input->Direction != EGPD_Input || Input->PinType.PinCategory != Schema::PC_Exec ||
                Input->PinName != Schema::PN_Execute) return TEXT("ambiguous or broken execution wire");
            auto* Node = Input->GetOwningNode();
            if (Path.Contains(Node) || ++ActionCount > 64) return TEXT("loop or event larger than 64 actions");
            Path.Add(Node);
            if (Node->GetDesiredEnabledState() == ENodeEnabledState::Disabled)
                return TEXT("disabled action ") + Node->GetName();
            auto Item = MakeShared<FJsonObject>();
            Actions.Add(MakeShared<FJsonValueObject>(Item));
            Pin = Node->FindPin(Schema::PN_Then, EGPD_Output);
            if (Node->IsA<UK2Node_IfThenElse>())
            {
                JsonValue Condition;
                FString Error = Expression(Node->FindPin(Schema::PN_Condition, EGPD_Input), Condition);
                if (!Error.IsEmpty()) return Error;
                Values Yes, No;
                Error = Walk(Pin, Yes, Depth + 1, Path);
                if (!Error.IsEmpty()) return Error;
                Error = Walk(Node->FindPin(Schema::PN_Else, EGPD_Output), No, Depth + 1, Path);
                if (!Error.IsEmpty()) return Error;
                if (Yes.IsEmpty() && No.IsEmpty()) return TEXT("empty branch");
                Item->SetStringField(TEXT("kind"), TEXT("branch"));
                Item->SetField(TEXT("condition"), Condition);
                Item->SetArrayField(TEXT("then"), Yes);
                Item->SetArrayField(TEXT("else"), No);
                return {};
            }
            if (Node->IsA<UK2Node_ExecutionSequence>())
            {
                Values Steps;
                for (auto* Output : Node->Pins)
                {
                    if (!Output || Output->Direction != EGPD_Output ||
                        Output->PinType.PinCategory != Schema::PC_Exec || Output->LinkedTo.IsEmpty()) continue;
                    Values Step;
                    const FString Error = Walk(Output, Step, Depth + 1, Path);
                    if (!Error.IsEmpty()) return Error;
                    Steps.Add(MakeShared<FJsonValueArray>(Step));
                }
                if (Steps.IsEmpty()) return TEXT("empty sequence");
                Item->SetStringField(TEXT("kind"), TEXT("sequence"));
                Item->SetArrayField(TEXT("steps"), Steps);
                return {};
            }
            if (auto* Set = Cast<UK2Node_VariableSet>(Node))
            {
                const FName Name = Variable(Set);
                auto* ValuePin = Set->FindPin(Name, EGPD_Input);
                if (Name.IsNone() || !ValuePin || Types.FindRef(Name) != ScalarType(ValuePin->PinType))
                    return TEXT("unsupported assignment ") + Set->VariableReference.GetMemberName().ToString();
                JsonValue Value;
                const FString Error = Expression(ValuePin, Value);
                if (!Error.IsEmpty()) return Error;
                Item->SetStringField(TEXT("kind"), TEXT("set_variable"));
                Item->SetStringField(TEXT("name"), Name.ToString());
                Item->SetField(TEXT("value"), Value);
                continue;
            }
            auto* Call = Cast<UK2Node_CallFunction>(Node);
            if (!Call) return TEXT("unsupported control flow ") + Node->GetName();
            if (Call->GetTargetFunction() == UKismetSystemLibrary::StaticClass()->FindFunctionByName(TEXT("Delay")))
            {
                auto* Duration = Call->FindPin(TEXT("Duration"), EGPD_Input);
                for (auto* Arg : Call->Pins)
                {
                    if (Arg && Arg->Direction == EGPD_Input && Arg->PinType.PinCategory != Schema::PC_Exec &&
                        (Arg->bOrphanedPin || Arg->HasAnyConnections())) return TEXT("dynamic or stale Delay input");
                }
                auto Seconds = Duration ? LiteralValue(Duration) : nullptr;
                if (!Seconds || Seconds->Type != EJson::Number || Seconds->AsNumber() < 0. || Seconds->AsNumber() > 3600.)
                    return TEXT("Delay needs literal duration between 0 and 3600 seconds");
                Values Then;
                const FString Error = Walk(Pin, Then, Depth + 1, Path);
                if (!Error.IsEmpty()) return Error;
                if (Then.IsEmpty()) return TEXT("Delay has no continuation");
                Item->SetStringField(TEXT("kind"), TEXT("delay"));
                // Shared latent calls coalesce until completion, even when two
                // different execution paths reach this same Delay node.
                Item->SetStringField(TEXT("id"), Call->NodeGuid.IsValid()
                    ? Call->NodeGuid.ToString(EGuidFormats::Digits) : Call->GetName());
                Item->SetField(TEXT("seconds"), Seconds);
                Item->SetArrayField(TEXT("then"), Then);
                return {};
            }
            const FString Error = Action(Call, Level, *Item);
            if (!Error.IsEmpty()) return Node->GetName() + TEXT(" ") + Error;
        }
        return {};
    }
};
