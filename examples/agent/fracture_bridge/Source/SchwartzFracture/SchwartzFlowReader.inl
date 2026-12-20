// Use the generated class for level defaults, and read each individual placed
// object for actor overrides. Never substitute another instance's values.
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

void Declarations(UBlueprint* BP, AActor* Self, MemberTypes& Types, Values& Variables, TSet<FString>& Names,
                  TFunctionRef<void(const FString&)> Warn)
{
    UClass* Class = BP->GeneratedClass;
    const UObject* Defaults = Self;
    if (!Self && Class) Defaults = Class->GetDefaultObject(false);
    for (const FBPVariableDescription& Variable : BP->NewVariables)
    {
        const FName Name = Variable.VarName;
        const FString Type = ScalarType(Variable.VarType);
        auto* Property = Defaults ? Class->FindPropertyByName(Name) : nullptr;
        JsonValue Value;
        if (!Type.IsEmpty() && Property && Property->GetOwnerClass() == Class && Property->ArrayDim == 1 &&
            !Property->HasAnyPropertyFlags(CPF_Net | CPF_RepNotify | CPF_EditorOnly))
            Value = InitialValue(Property, Defaults);
        const FString Key = Self ? Self->GetName() + TEXT(".") + Name.ToString() : Name.ToString();
        if (!Value || Types.Num() >= 256 || Name.ToString().Len() > 128 ||
            Variables.Num() >= 4096 || Names.Contains(Key.ToLower()) ||
            (Value->Type == EJson::String && Value->AsString().Len() > 2048))
        {
            Warn(TEXT("skipped unsupported, duplicate or excess member ") + Key);
            continue;
        }
        Types.Add(Name, Type);
        auto Row = MakeShared<FJsonObject>();
        Names.Add(Key.ToLower());
        Row->SetStringField(TEXT("name"), Key);
        if (Self) Row->SetStringField(TEXT("owner"), Self->GetName());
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
    UBlueprint* BP;
    AActor* Owner;
    const MemberTypes& Types;
    int32 ActionCount = 0;
    int32 Terms = 0;

    FString Scoped(const FString& Name) const
    {
        return Owner ? Owner->GetName() + TEXT(".") + Name : Name;
    }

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
                return TEXT("unresolved member ") + Source->PinName.ToString();
            Object->SetStringField(TEXT("get"), Scoped(Name.ToString()));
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

    // Resolve only direct calls to a parameterless event or impure function
    // declared here. Graph expansion never invokes the generated UFunction.
    UEdGraphNode* Entry(UK2Node_CallFunction* Call) const
    {
        auto* Fn = Call->GetTargetFunction();
        if (!Fn || Fn->NumParms != 0 ||
            Fn->HasAnyFunctionFlags(FUNC_Native | FUNC_Net | FUNC_BlueprintPure | FUNC_Static) ||
            (Fn->GetOuterUClass() != BP->GeneratedClass && Fn->GetOuterUClass() != BP->SkeletonGeneratedClass))
            return nullptr;
        auto* TargetPin = Call->FindPin(Schema::PN_Self, EGPD_Input);
        if (TargetPin && (TargetPin->DefaultObject || TargetPin->HasAnyConnections())) return nullptr;
        const FName Name = Fn->GetFName();
        for (UEdGraph* Graph : BP->UbergraphPages)
        {
            if (!IsValid(Graph)) continue;
            for (UEdGraphNode* Node : Graph->Nodes)
            {
                auto* Event = Cast<UK2Node_CustomEvent>(Node);
                if (Event && Event->CustomFunctionName == Name) return Event;
            }
        }
        for (UEdGraph* Graph : BP->FunctionGraphs)
        {
            if (!IsValid(Graph) || Graph->GetFName() != Name) continue;
            for (UEdGraphNode* Node : Graph->Nodes)
                if (Node && Node->IsA<UK2Node_FunctionEntry>()) return Node;
        }
        return nullptr;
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
            if (Node->IsA<UK2Node_FunctionResult>())
            {
                // In a sequence an early return would cancel later steps.
                for (auto* Previous : Path)
                    if (Previous->GetGraph() == Node->GetGraph() && Previous->IsA<UK2Node_ExecutionSequence>())
                        return TEXT("early function return inside a sequence");
                return {};
            }
            if (auto* Call = Cast<UK2Node_CallFunction>(Node))
            {
                if (auto* Begin = Entry(Call))
                {
                    if (Path.Contains(Begin) || Begin->GetDesiredEnabledState() == ENodeEnabledState::Disabled)
                        return TEXT("recursive or disabled self call ") + Begin->GetName();
                    auto BodyPath = Path;
                    BodyPath.Add(Begin);
                    Values Body;
                    auto* Next = Node->FindPin(Schema::PN_Then, EGPD_Output);
                    const bool Resume = Next && Next->HasAnyConnections();
                    const int32 ChildDepth = Depth + (Resume ? 1 : 0);
                    FString Error = Walk(Begin->FindPin(Schema::PN_Then, EGPD_Output), Body, ChildDepth, BodyPath);
                    if (!Error.IsEmpty()) return Error;
                    if (Body.IsEmpty()) return TEXT("empty self call ") + Begin->GetName();
                    if (!Resume)
                    {
                        Actions.Append(Body);
                        return {};
                    }
                    // Delay in a custom event defers only the event's remainder.
                    // The caller's continuation runs immediately in a new step.
                    Values Rest;
                    Error = Walk(Next, Rest, ChildDepth, Path);
                    if (!Error.IsEmpty()) return Error;
                    if (Rest.IsEmpty())
                    {
                        Actions.Append(Body);
                        return {};
                    }
                    auto Sequence = MakeShared<FJsonObject>();
                    Sequence->SetStringField(TEXT("kind"), TEXT("sequence"));
                    Values Steps{MakeShared<FJsonValueArray>(Body), MakeShared<FJsonValueArray>(Rest)};
                    Sequence->SetArrayField(TEXT("steps"), Steps);
                    Actions.Add(MakeShared<FJsonValueObject>(Sequence));
                    return {};
                }
            }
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
                Item->SetStringField(TEXT("name"), Scoped(Name.ToString()));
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
                Item->SetStringField(TEXT("id"), Scoped(Call->NodeGuid.IsValid()
                    ? Call->NodeGuid.ToString(EGuidFormats::Digits) : Call->GetName()));
                Item->SetField(TEXT("seconds"), Seconds);
                Item->SetArrayField(TEXT("then"), Then);
                return {};
            }
            const FString Error = Action(Call, Level, Owner, *Item);
            if (!Error.IsEmpty()) return Node->GetName() + TEXT(" ") + Error;
        }
        return {};
    }
};
