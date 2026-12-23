#include "AC2GameMode.h"
#include "AC2GameUI.h"
#include "AC2Network.h"
#include "AC2WorldGrid.h"
#include "AC2Explorer.h"
#include "AC2WorldStream.h"
#include "ProceduralMeshComponent.h"
#include "Components/CapsuleComponent.h"
#include "Engine/Engine.h"
#include "Engine/GameInstance.h"
#include "Engine/World.h"
#include "GameFramework/WorldSettings.h"
#include "Misc/AutomationTest.h"
#include "Misc/FileHelper.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"

#if WITH_DEV_AUTOMATION_TESTS
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FAC2InventoryTransferTest,"AC2.Network.InventoryGiveAndDrop",
    EAutomationTestFlags::EditorContext|EAutomationTestFlags::EngineFilter)
bool FAC2InventoryTransferTest::RunTest(const FString&)
{
    const auto Init=UWorld::InitializationValues().AllowAudioPlayback(false).RequiresHitProxies(false)
        .CreateNavigation(false).CreateAISystem(false).ShouldSimulatePhysics(false).CreateFXSystem(false);
    auto* World=UWorld::CreateWorld(EWorldType::Game,false,NAME_None,nullptr,true,ERHIFeatureLevel::Num,&Init);
    GEngine->CreateNewWorldContext(EWorldType::Game).SetCurrentWorld(World);
    World->SetGameInstance(NewObject<UGameInstance>(GEngine));
    World->GetWorldSettings()->DefaultGameMode=AAC2GameMode::StaticClass();World->SetGameMode(FURL());
    World->InitializeActorsForPlay(FURL());auto* Mode=World->GetAuthGameMode<AAC2GameMode>();Mode->FrontEnd=false;
    Mode->DatDirectory=AC2::ResolveDatDirectory(TEXT(""));
    auto* PC=World->SpawnActor<AAC2PlayerController>();PC->MyHUD=World->SpawnActor<AAC2HUD>();PC->MyHUD->SetOwner(PC);
    FAC2CharacterProfile Player;Player.Id=FGuid::NewGuid().ToString();Player.Name=TEXT("Transfer tester");
    Mode->Characters.Characters.Add(Player);Mode->Characters.ActiveId=Player.Id;
    Mode->Network=MakeUnique<FAC2Network>(Mode);auto& Net=*Mode->Network;
    Net.Phase=TEXT("world");Net.PlayerId=TEXT("2305843009213695062");Net.Cell=0x12340001;
    const FString Item=TEXT("9223372036854776099"),Recipient=TEXT("9223372036854777737");
    auto Event=[](const TCHAR* Type,const FString& Id){auto J=MakeShared<FJsonObject>();
        J->SetStringField(TEXT("event"),Type);J->SetStringField(TEXT("id"),Id);return J;};
    auto Bag=Event(TEXT("inventory"),Net.PlayerId);Bag->SetArrayField(TEXT("items"),{MakeShared<FJsonValueString>(Item)});
    Bag->SetArrayField(TEXT("equipment"),{});Net.Handle(Bag);
    auto Create=Event(TEXT("object"),Item);Create->SetStringField(TEXT("container"),Net.PlayerId);
    Mode->CharacterCatalog.LoadNetworkItem(Mode->DatDirectory,0x47001aed);
    const auto* IcefireGlyph=Mode->CharacterCatalog.Items.Find(0x47001aed);
    const bool Icefire=IcefireGlyph && IcefireGlyph->UseTargets==1;
    Net.PublicIcefire=true;
    TestEqual(TEXT("Detect known stock templates only on the Icefire profile"),Net.HasIncompatibleIcefireData(),!Icefire);
    Net.PublicIcefire=false;
    TestFalse(TEXT("Other servers can use their own templates"),Net.HasIncompatibleIcefireData());

    const FString StoneId=TEXT("9223372036855619198");
    auto Stone=Event(TEXT("object"),StoneId);
    Stone->SetNumberField(TEXT("entity"),Icefire?0x47002e0cu:0x47001573u);
    auto StoneVisual=MakeShared<FJsonObject>();StoneVisual->SetNumberField(TEXT("did"),0x1f0002f4);
    Stone->SetObjectField(TEXT("visual"),StoneVisual);
    auto StonePose=MakeShared<FJsonObject>();StonePose->SetNumberField(TEXT("cell"),0x029a0100);
    StonePose->SetArrayField(TEXT("position"),{MakeShared<FJsonValueNumber>(0),MakeShared<FJsonValueNumber>(0),MakeShared<FJsonValueNumber>(0)});
    Stone->SetObjectField(TEXT("placement"),StonePose);Net.Handle(Stone);
    const auto& PlacedStone=*Net.Objects[StoneId];
    if(TestTrue(TEXT("Native teaching stone cooks on an Icefire world instance"),PlacedStone.Solid && PlacedStone.Actor.IsValid())){
        const auto Bounds=PlacedStone.Actor->GetComponentsBoundingBox(true);
        const FVector Center=Bounds.GetCenter(),Side(Bounds.GetExtent().X+160,0,0);
        FHitResult Hit;
        TestTrue(TEXT("Player capsule hits the placed stone"),World->SweepSingleByChannel(Hit,Center-Side,Center+Side,
            FQuat::Identity,ECC_Pawn,FCollisionShape::MakeCapsule(34,88)) && Hit.GetActor()==PlacedStone.Actor.Get());
    }
    Net.ExaminationId=StoneId;
    auto Examine=Event(TEXT("examination"),StoneId);
    auto Line=MakeShared<FJsonObject>();Line->SetNumberField(TEXT("kind"),0x40000006);
    Examine->SetArrayField(TEXT("nodes"),{MakeShared<FJsonValueObject>(Line)});Net.Handle(Examine);
    TestTrue(TEXT("An empty stone examination recovers its actual DAT lesson"),Net.ExaminationRows.ContainsByPredicate([](const auto& Row){return Row.Text.Contains(TEXT("Training Stone"));}));
    auto Info=MakeShared<FJsonObject>();Info->SetStringField(TEXT("resolved"),TEXT(""));Info->SetStringField(TEXT("literal"),TEXT("Stone instructions"));
    Line->SetNumberField(TEXT("kind"),0x40000004);Line->SetObjectField(TEXT("text"),Info);Net.Handle(Examine);
    TestTrue(TEXT("Server stone instructions survive an empty localization and appear once"),
        Net.ExaminationRows.Num()==1 && Net.ExaminationRows[0].Text==TEXT("Stone instructions"));
    Net.ExaminationId.Reset();
    const uint32 Tool=Icefire?0x47001af1u:0x47001587u;
    Create->SetNumberField(TEXT("entity"),Tool);Create->SetNumberField(TEXT("quantity"),3);Net.Handle(Create);
    const auto* ToolDefinition=Mode->CharacterCatalog.Items.Find(Tool);
    TestTrue(TEXT("The hand-in uses the active DAT's Imbued Digging Tool"),ToolDefinition && ToolDefinition->Name==TEXT("Imbued Digging Tool"));
    const uint32 Scout=Icefire?0x47002e03u:0x47001580u;
    Mode->CharacterCatalog.LoadNetworkItem(Mode->DatDirectory,Scout);
    TestEqual(TEXT("Shelter Scout is an NPC in the active DAT"),Net.SelectionLook(Scout).Category,uint32(AC2Radar::NPCs));
    auto NPC=MakeUnique<FAC2Network::FObject>();NPC->Entity=Scout;NPC->Health=0;
    NPC->Actor=World->SpawnActor<AActor>();NPC->Placed=true;NPC->Cell=Net.Cell;Net.Objects.Add(Recipient,MoveTemp(NPC));
    void* Commands=nullptr;
    if(TestTrue(TEXT("Capture bridge IPC"),FPlatformProcess::CreatePipe(Commands,Net.Write,true)))
    {
        const auto UI=SNew(SAC2GameUI).Mode(Mode);UI->ShowInventory=true;
        UI->Native.RootOffsets.Reset();UI->Native.RootSizes.Reset();
        const auto G=FGeometry::MakeRoot(FVector2D(1600,900),FSlateLayoutTransform());
        UI->Tick(G,FPlatformTime::Seconds(),.016f);
        // Sweep a label across the selected name one pixel at a time.
        const TArray<FIntRect> Reserved={FIntRect(100,100,180,120)};
        for(int32 X=174;X<=182;++X)
        {
            FIntRect Label(X,100,X+60,120);
            TestTrue(TEXT("Panning preserves the nameplate"),UI->PlaceWorldText(Label,Reserved,50));
            TestEqual(TEXT("One-pixel pan never jumps a line"),Label.Min,FIntPoint(FMath::Max(180,X),100));
        }
        FIntRect Below(102,119,178,139);
        TestTrue(TEXT("Overlapping the lower edge keeps a label below its neighbor"),UI->PlaceWorldText(Below,Reserved,50));
        TestEqual(TEXT("A one-pixel vertical overlap moves one pixel"),Below.Min,FIntPoint(102,120));
        const auto& Layout=UI->Native.Layouts[0x22000001];
        // Both retail layouts declare the back slot but position its frame outside the paper doll.
        const auto* Back=Layout.Find(TEXT("Back_Slot"));
        if(TestNotNull(TEXT("Native back slot declaration"),Back))
        {
            const auto* Frame=Layout.Controls.FindByPredicate([&](const auto& C){return C.Id==Back->Parent;});
            const auto* Doll=Frame?Layout.Controls.FindByPredicate([&](const auto& C){return C.Id==Frame->Parent;}):nullptr;
            TestTrue(TEXT("Authored back frame lies outside the paper doll"),Doll && !Doll->Rect.Intersect(Frame->Rect));
        }
        for(const TCHAR* Name:{TEXT("Head"),TEXT("Torso"),TEXT("Legs"),TEXT("Feet"),TEXT("Hands"),
                                TEXT("PrimaryHand"),TEXT("SecondaryHand"),TEXT("PrimaryRing"),TEXT("SecondaryRing"),TEXT("Necklace")})
            TestNotNull(FString::Printf(TEXT("%s equipment slot in the active DAT"),Name),UI->Native.Find(*(FString(Name)+TEXT("_Slot"))));
        auto Read=[&](){return FPlatformProcess::ReadPipe(Commands);};Read();
        const FString Corpse=TEXT("9223372036854775960"),FirstLoot=TEXT("9223372036854775961"),SecondLoot=TEXT("9223372036854775962");
        Net.LootContainer=Corpse;Net.LootItems={FirstLoot,SecondLoot};UI->Rebuild();
        const auto* SecondSlot=UI->Buttons.Find(TEXT("LootItem1"));
        if(TestNotNull(TEXT("Second corpse slot is drawn"),SecondSlot)){
            const FVector2D P=G.LocalToAbsolute(FVector2D((SecondSlot->Left+SecondSlot->Right)/2,(SecondSlot->Top+SecondSlot->Bottom)/2)*UI->Scale);
            auto Click=[&](){UI->OnMouseButtonDoubleClick(G,FPointerEvent(0,P,P,{EKeys::LeftMouseButton},EKeys::LeftMouseButton,0,FModifierKeysState()));};
            // The first item leaves the corpse between drawing the slots and receiving input.
            Net.LootItems.RemoveAt(0);Click();
            TSharedPtr<FJsonObject> Request;
            if(TestTrue(TEXT("Displayed item transmits one request after a slot shift"),FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(Read()),Request))){
                TestEqual(TEXT("Take the displayed item"),Request->GetStringField(TEXT("id")),SecondLoot);
                TestEqual(TEXT("Use its current ordinal"),Request->GetIntegerField(TEXT("from")),0);
                TestEqual(TEXT("Use its open container"),Request->GetStringField(TEXT("container")),Corpse);
            }
            Click();TestTrue(TEXT("Repeated input while pickup is pending is silent"),Read().IsEmpty());
            auto Rejected=Event(TEXT("inventory_acquired"),SecondLoot);Rejected->SetNumberField(TEXT("status"),1047);
            Net.Handle(Rejected);
            TestTrue(TEXT("1047 identifies a source-container mismatch"),Mode->Notice.Contains(TEXT("source container")));
            Click();TestTrue(TEXT("Rejected pickup can be retried"),!Read().IsEmpty());
            auto Unreachable=Event(TEXT("error"),TEXT(""));Unreachable->SetNumberField(TEXT("code"),57);
            Unreachable->SetStringField(TEXT("item"),FirstLoot);Net.Handle(Unreachable);
            Click();TestTrue(TEXT("An unrelated use error leaves the pending pickup alone"),Read().IsEmpty());
            Unreachable->SetStringField(TEXT("item"),SecondLoot);Net.Handle(Unreachable);
            Click();TestTrue(TEXT("A failed item use releases only that pending pickup"),!Read().IsEmpty());
        }
        TestTrue(TEXT("Loot window handles its close button"),UI->JournalAction(TEXT("LootClose")));
        TSharedPtr<FJsonObject> Close;
        if(TestTrue(TEXT("Closing sends a single inventory request"),FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(Read()),Close))){
            TestEqual(TEXT("Loot window requests a close"),Close->GetStringField(TEXT("command")),FString(TEXT("close_container")));
            TestEqual(TEXT("Close uses the open corpse IID"),Close->GetStringField(TEXT("id")),Corpse);
        }
        Net.CloseLoot();
        TestTrue(TEXT("Closing the dismissed window is silent"),Read().IsEmpty());
        UI->Rebuild();
        auto Check=[&](const TCHAR* Action){TSharedPtr<FJsonObject> J;
            if(TestTrue(TEXT("One complete inventory request"),FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(Read()),J))){
                TestEqual(TEXT("Correct action"),J->GetStringField(TEXT("command")),FString(Action));
                TestEqual(TEXT("Preserve full item identity"),J->GetStringField(TEXT("id")),Item);
                const int32 ExpectedQuantity=Icefire && FString(Action)==TEXT("give_item")?1:3;
                TestEqual(TEXT("Give one quest tool or transfer the ordinary stack"),J->GetIntegerField(TEXT("quantity")),ExpectedQuantity);
                TestEqual(TEXT("Current bag ordinal"),J->GetIntegerField(TEXT("from")),0);
                if(FString(Action)==TEXT("give_item")){
                    TestEqual(TEXT("Actual hovered recipient"),J->GetStringField(TEXT("target")),Recipient);
                    if(Icefire)TestEqual(TEXT("Scout gift carries her DAT entity type"),J->GetIntegerField(TEXT("recipient_type")),0x2004f);
                }
            }};
        const auto* Cell=UI->Buttons.Find(TEXT("Cell0"));
        if(TestNotNull(TEXT("Inventory drag target exists"),Cell)){
            const FVector2D Start((Cell->Left+Cell->Right)*.5,(Cell->Top+Cell->Bottom)*.5),End(800,150);
            TestFalse(TEXT("Recipient is outside all windows"),UI->OwnsPointer(End));
            auto Drag=[&](FVector2D To){const auto A=G.LocalToAbsolute(Start*UI->Scale),B=G.LocalToAbsolute(To*UI->Scale);
                UI->OnMouseButtonDown(G,FPointerEvent(0,A,A,{EKeys::LeftMouseButton},EKeys::LeftMouseButton,0,FModifierKeysState()));
                UI->OnMouseMove(G,FPointerEvent(0,B,A,{EKeys::LeftMouseButton},EKeys::Invalid,0,FModifierKeysState()));
                UI->OnMouseButtonUp(G,FPointerEvent(0,B,B,{},EKeys::LeftMouseButton,0,FModifierKeysState()));};
            for(int32 Pack=1;Pack<=3;++Pack)
            {
                const TCHAR* Tabs[]={TEXT("PackMainButton"),TEXT("PackOneButton"),TEXT("PackTwoButton"),TEXT("PackThreeButton")};
                const FName Tab(Tabs[Pack]);
                const auto* Button=UI->Buttons.Find(Tab);
                if(!TestNotNull(TEXT("Side pack button"),Button))continue;
                Drag(FVector2D((Button->Left+Button->Right)/2,(Button->Top+Button->Bottom)/2));
                TSharedPtr<FJsonObject> Move;
                if(TestTrue(TEXT("Dragging onto a closed pack sends one move"),FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(Read()),Move))){
                    TestEqual(TEXT("Move targets the side pack"),Move->GetIntegerField(TEXT("to")),Net.PackStart(Pack));
                    TestEqual(TEXT("Original IID"),Move->GetStringField(TEXT("id")),Item);
                }
                auto PackSnapshot=Event(TEXT("bag"),Net.PlayerId);
                PackSnapshot->SetArrayField(TEXT("items"),{MakeShared<FJsonValueString>(Item)});
                TArray<TSharedPtr<FJsonValue>> Segments;
                for(int32 I=0;I<4;++I){
                    TArray<TSharedPtr<FJsonValue>> Pair={MakeShared<FJsonValueNumber>(I?12:42),MakeShared<FJsonValueNumber>(I==Pack?1:0)};
                    Segments.Add(MakeShared<FJsonValueArray>(Pair));
                }
                PackSnapshot->SetArrayField(TEXT("segments"),Segments);Net.Handle(PackSnapshot);UI->Action(Tab);UI->Rebuild();
                const FString CellName=FString::Printf(TEXT("Cell%d"),Net.PackStart(Pack));
                TestTrue(TEXT("The side pack shows its item after a fresh server snapshot"),UI->Hints.Contains(FName(*CellName)));
                TestEqual(TEXT("Other packs stay empty"),Net.PackUsed(0),0);
                PackSnapshot->RemoveField(TEXT("segments"));Net.Handle(PackSnapshot);UI->Action(TEXT("Pack0"));UI->Rebuild();
                Read();
            }
            const FString Chest=TEXT("9313444020089714433");
            auto ChestObject=MakeUnique<FAC2Network::FObject>();ChestObject->EntityType=0x20103;
            Net.Objects.Add(Chest,MoveTemp(ChestObject));Net.LootContainer=Chest;
            Net.LootItems.Reset();UI->Rebuild();
            const auto* Container=UI->Native.Find(TEXT("ExternalContainer"));
            const auto* List=Container?UI->Native.Descendant(*Container,TEXT("ContainerListBox")):nullptr;
            if(TestNotNull(TEXT("External chest item grid is available"),List)){
                const FVector2D Into(List->Clip.Min.X+12,List->Clip.Min.Y+12);
                Mode->Characters.Active()->Items[0].Quantity=100000;
                Drag(Into);
                TestTrue(TEXT("Chest stack drag waits for a quantity"),Read().IsEmpty() && UI->DepositSource==Item);
                UI->FinishChestDeposit(false);
                TestTrue(TEXT("Cancel sends nothing"),Read().IsEmpty());
                Drag(Into);
                UI->DepositAmount=70001;
                UI->FinishChestDeposit(true);
                TSharedPtr<FJsonObject> Deposit;
                if(TestTrue(TEXT("Dropping a stack into the empty chest emits one request"),FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(Read()),Deposit))){
                    TestEqual(TEXT("Deposit command"),Deposit->GetStringField(TEXT("command")),FString(TEXT("deposit_item")));
                    TestEqual(TEXT("Selected 32-bit quantity"),Deposit->GetIntegerField(TEXT("quantity")),70001);
                    TestEqual(TEXT("Chest identity"),Deposit->GetStringField(TEXT("target")),Chest);
                    TestEqual(TEXT("Chest DAT type"),Deposit->GetIntegerField(TEXT("recipient_type")),0x20103);
                    TestEqual(TEXT("First chest slot"),Deposit->GetIntegerField(TEXT("to")),0);
                }
                TestTrue(TEXT("Dragging waits for the server transfer"),Net.OwnsInventoryItem(Item));
                const FString Child=TEXT("9223372036854776117");
                auto Split=Event(TEXT("inventory_acquired"),Child);
                Split->SetStringField(TEXT("source_item"),Item);
                Split->SetStringField(TEXT("from"),Net.PlayerId);
                Split->SetStringField(TEXT("owner"),Chest);
                Split->SetNumberField(TEXT("slot"),0);
                Split->SetNumberField(TEXT("status"),0);
                Split->SetBoolField(TEXT("source_retained"),true);
                Net.Handle(Split);
                TestTrue(TEXT("Split receipt keeps the source and inserts the child"),Net.OwnsInventoryItem(Item)
                    && Net.LootItems.Num()==1 && Net.LootItems[0]==Child);
                Split->SetStringField(TEXT("id"),Item);Split->SetBoolField(TEXT("merged"),true);Net.Handle(Split);
                auto Quantity=Event(TEXT("quality"),Item);
                Quantity->SetNumberField(TEXT("table"),4);Quantity->SetNumberField(TEXT("key"),0x106);
                Quantity->SetNumberField(TEXT("value"),17654);Net.Handle(Quantity);
                TestTrue(TEXT("Partial merge updates the existing stack and keeps one chest item"),Net.OwnsInventoryItem(Item)
                    && Mode->Characters.Active()->Items[0].Quantity==17654 && Net.LootItems.Num()==1 && Net.LootItems[0]==Child);
                auto Stored=MakeUnique<FAC2Network::FObject>();Stored->Quantity=82346;Net.Objects.Add(Child,MoveTemp(Stored));
                UI->Rebuild();
                const auto* ChestCell=UI->Buttons.Find(TEXT("LootItem0"));
                if(TestNotNull(TEXT("Stored stack has a drag source"),ChestCell)){
                    auto From=G.LocalToAbsolute(FVector2D(ChestCell->Left+8,ChestCell->Top+8)*UI->Scale);
                    auto To=G.LocalToAbsolute(Start*UI->Scale);
                    UI->OnMouseButtonDown(G,FPointerEvent(0,From,From,{EKeys::LeftMouseButton},EKeys::LeftMouseButton,0,FModifierKeysState()));
                    UI->OnMouseMove(G,FPointerEvent(0,To,From,{EKeys::LeftMouseButton},EKeys::Invalid,0,FModifierKeysState()));
                    UI->OnMouseButtonUp(G,FPointerEvent(0,To,To,{},EKeys::LeftMouseButton,0,FModifierKeysState()));
                    TestTrue(TEXT("Chest drag waits for a withdrawal quantity"),UI->WithdrawingStack && UI->DepositSource==Child && Read().IsEmpty());
                    UI->DepositAmount=70001;UI->FinishChestDeposit(true);
                    TSharedPtr<FJsonObject> Take;
                    if(TestTrue(TEXT("One confirmed chest withdrawal"),FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(Read()),Take))){
                        TestEqual(TEXT("Drag uses MoveItem"),Take->GetStringField(TEXT("command")),FString(TEXT("withdraw_item")));
                        TestEqual(TEXT("Takes from the original chest item"),Take->GetStringField(TEXT("id")),Child);
                        TestEqual(TEXT("Preserves 32-bit amount"),Take->GetIntegerField(TEXT("quantity")),70001);
                        TestEqual(TEXT("Targets the backpack stack"),Take->GetIntegerField(TEXT("to")),0);
                    }
                }
                Split->SetStringField(TEXT("source_item"),Child);Split->SetStringField(TEXT("id"),Child);
                Split->SetStringField(TEXT("from"),Chest);Split->SetStringField(TEXT("owner"),Net.PlayerId);
                Net.Handle(Split);
                TestTrue(TEXT("Partial withdrawal merge leaves the source in the chest only"),
                    Net.LootItems.Contains(Child) && !Net.OwnsInventoryItem(Child) && Net.OwnsInventoryItem(Item));
                Split->SetBoolField(TEXT("source_retained"),false);Net.Handle(Split);
                TestTrue(TEXT("Whole withdrawal merge retires the chest source"),Net.LootItems.IsEmpty() && !Net.OwnsInventoryItem(Child));
                Net.Objects.Remove(Child);
                Mode->Characters.Active()->Items[0].Quantity=3;
            }
            Net.LootContainer.Reset();Net.Objects.Remove(Chest);UI->Rebuild();
            Net.TargetId=Recipient;
            UI->DrawWorldLabel(TEXT("Shelter Scout"),FVector2D(800,145),true);
            UI->WorldNameRects.Add(TEXT("overlapping-name"),FSlateRect(780,130,820,170));
            TestEqual(TEXT("The visible selected label wins an overlap"),UI->WorldNameAt(End),Recipient);
            UI->HoverObject=TEXT("stale-hover");Drag(End);Check(TEXT("give_item"));
            TestTrue(TEXT("Sending a gift does not remove inventory"),Net.OwnsInventoryItem(Item));
            if(Icefire){
                Net.Objects[Recipient]->Entity=0x47002e05;Drag(End);
                TestTrue(TEXT("A Sentry hand-in keeps the tool and sends nothing"),Read().IsEmpty() && Net.OwnsInventoryItem(Item) && Mode->Notice.Contains(TEXT("Shelter Scout")));
                Net.Objects[Recipient]->Entity=Scout;
                auto Journal=Event(TEXT("quests"),Net.PlayerId);Journal->SetBoolField(TEXT("replace"),true);
                Journal->SetArrayField(TEXT("items"),{});Net.Handle(Journal);Drag(End);
                TestTrue(TEXT("Known missing quest points to the Guard"),Read().IsEmpty() && Mode->Notice.Contains(TEXT("Shelter Guard")));
                auto Quest=MakeShared<FJsonObject>();Quest->SetNumberField(TEXT("id"),0x40000088);
                Quest->SetNumberField(TEXT("status"),0x10000000);Quest->SetNumberField(TEXT("phase"),2);
                Journal->SetArrayField(TEXT("items"),{MakeShared<FJsonValueObject>(Quest)});Net.Handle(Journal);Drag(End);
                TestTrue(TEXT("Early Scout hand-in points to the four stones"),Read().IsEmpty() && Mode->Notice.Contains(TEXT("four training stones")));
                Net.Objects[Recipient]->Entity=0x47002e05;Drag(End);
                TestTrue(TEXT("Early Sentry hand-in points to the current journal step and keeps the tool"),
                    Read().IsEmpty() && Mode->Notice.Contains(TEXT("four training stones")) && Net.OwnsInventoryItem(Item));
                Quest->SetNumberField(TEXT("phase"),3);Net.Handle(Journal);Drag(End);
                TestTrue(TEXT("Sentry directs the player to the Scout once the Digger objective is active"),
                    Read().IsEmpty() && Mode->Notice.Contains(TEXT("Shelter Scout")));
                Net.Objects[Recipient]->Entity=Scout;
                Drag(End);Check(TEXT("give_item"));
                Quest->SetNumberField(TEXT("phase"),4);Net.Handle(Journal);Drag(End);Check(TEXT("give_item"));
                Quest->SetNumberField(TEXT("id"),1234); // realm-local ID
                auto PhaseText=MakeShared<FJsonObject>();
                PhaseText->SetNumberField(TEXT("key"),0x2e591e52);
                PhaseText->SetNumberField(TEXT("table"),0x250009e0);
                Quest->SetObjectField(TEXT("journal"),PhaseText);Net.Handle(Journal);Drag(End);
                TestTrue(TEXT("Shared phase key from another quest cannot authorize the gift"),Read().IsEmpty());
                PhaseText->SetNumberField(TEXT("table"),0x250c17ee);Net.Handle(Journal);Drag(End);Check(TEXT("give_item"));
                Journal->SetBoolField(TEXT("replace"),false);Quest->RemoveField(TEXT("journal"));
                Net.Handle(Journal);Drag(End);Check(TEXT("give_item"));
                Quest->SetNumberField(TEXT("status"),0x30000000);Net.Handle(Journal);Drag(End);
                TestTrue(TEXT("Finished tutorial leaves the extra tool in the player's pack"),
                    Read().IsEmpty() && Net.OwnsInventoryItem(Item));
            }
            {
                const uint32 Emblem = Icefire ? 0x4700111cu : 0x4700156du;
                Mode->CharacterCatalog.LoadNetworkItem(Mode->DatDirectory,Emblem);
                auto& Held=Mode->Characters.Active()->Items[0];
                Held.Definition=Emblem;
                Net.Objects[Recipient]->Entity=Icefire ? 0x47000f58u : 0x47001552u;
                Net.TargetId.Reset();
                Net.UseItem(0);
                TestTrue(TEXT("Emblem waits for the cache target"),Net.AwaitingItemTarget() && Read().IsEmpty());
                Net.TargetId=Recipient;
                Net.UseItem(0);
                TSharedPtr<FJsonObject> Unlock;
                if(TestTrue(TEXT("Emblem on cache sends a targeted use"),FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(Read()),Unlock)))
                {
                    TestEqual(TEXT("Order Cache action"),Unlock->GetStringField(TEXT("command")),FString(TEXT("use")));
                    TestEqual(TEXT("Emblem item"),Unlock->GetStringField(TEXT("item")),Held.NetworkId);
                    TestEqual(TEXT("Cache target"),Unlock->GetStringField(TEXT("target")),Recipient);
                }
                Held.Definition=Tool;
            }
            const uint32 GearId = Icefire ? 0x47001423u : 0x470015b0u;
            const uint32 BoneId = Icefire ? 0x470013fbu : 0x470015b8u;
            const uint32 FixedPump = Icefire ? 0x470014feu : 0x4700288cu;
            const uint32 Head = Icefire ? 0x47000620u : 0x4700109du;
            const uint32 Plans = Icefire ? 0x47001337u : 0x470015b9u;
            const uint32 FortMap = Icefire ? 0x470014a7u : 0x470015e1u;
            const uint32 Potion = Icefire ? 0x47001b8fu : 0x470015e3u;
            const uint32 Manuscript = Icefire ? 0x47001b8au : 0x470015eeu;
            const uint32 NotebookId = Icefire ? 0x47001b8du : 0x470015b1u;
            for (uint32 Definition : {Head, Plans, FortMap, Potion, Manuscript, NotebookId, FixedPump, Icefire ? 0x470014eau : 0x47002898u, Icefire ? 0x47001758u : 0x470022ecu,
                Icefire ? 0x47000affu : 0x470019dau, BoneId, GearId, Icefire ? 0x470006c6u : 0x470010f4u, Icefire ? 0x47001425u : 0x47002fa8u})
            {
                const bool Gear = Definition == GearId;
                auto& Held=Mode->Characters.Active()->Items[0];
                Held.Definition=Definition;
                Net.Objects[Recipient]->Entity=
                    Definition==Head ? (Icefire ? 0x4700332bu : 0x4700088au) :
                    Definition==Plans ? (Icefire ? 0x47002f7eu : 0x470015c0u) :
                    Definition==FortMap ? (Icefire ? 0x47002fd0u : 0x470015c6u) :
                    Definition==Potion ? (Icefire ? 0x470033c8u : 0x470015c8u) :
                    Definition==Manuscript ? (Icefire ? 0x470033cau : 0x470015cau) :
                    Definition==NotebookId ? (Icefire ? 0x470033ccu : 0x470015ccu) :
                    Definition==FixedPump ? (Icefire ? 0x4700301bu : 0x4700288bu) : Definition==BoneId ? (Icefire ? 0x47002fa9u : 0x470015c2u) : Gear ? (Icefire ? 0x47002de8u : 0x470015ceu) : (Icefire ? 0x47002fbcu : 0x470015c4u);
                Net.GiveItem(0,Recipient);
                TSharedPtr<FJsonObject> Gift;
                if(TestTrue(TEXT("Kehan and Warder hand-ins send gifts"),FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(Read()),Gift)))
                {
                    TestEqual(TEXT("Native Give action"),Gift->GetStringField(TEXT("command")),FString(TEXT("give_item")));
                    TestEqual(TEXT("Offer one quest item"),Gift->GetIntegerField(TEXT("quantity")),1);
                    TestEqual(TEXT("Captured receiver class"),Gift->GetIntegerField(TEXT("recipient_type")),0x2004f);
                }
                Held.Definition=Tool;
            }
            Net.Objects[Recipient]->Entity=Scout;
            Net.Objects[Recipient]->Dead=true;Drag(End);
            TestTrue(TEXT("Dead recipient never falls back to a ground drop"),Read().IsEmpty());
            Net.Objects[Recipient]->Dead=false;Net.Objects[Recipient]->MaxHealth=100;Drag(End);
            TestTrue(TEXT("Known depleted combat vitals prevent a gift"),Read().IsEmpty());
            Net.Objects[Recipient]->Entity=0x47001745;Drag(End);
            TestTrue(TEXT("Scenery/item recipient never becomes ground drop"),Read().IsEmpty());
            Net.Objects.Remove(Recipient);Drag(End);
            TestTrue(TEXT("Stale nameplate cannot give or accidentally drop"),Read().IsEmpty());
            Drag(FVector2D(-20,150));TestTrue(TEXT("Release outside viewport cancels"),Read().IsEmpty());
        }
        Net.DropItem(0);Check(TEXT("drop_item"));
        TestTrue(TEXT("Drop waits for authority"),Net.OwnsInventoryItem(Item));
        Mode->Characters.Active()->Items[0].Equipped=true;Net.DropItem(0);Net.GiveItem(0,Recipient);
        TestTrue(TEXT("Worn item cannot be transferred directly"),Read().IsEmpty());Mode->Characters.Active()->Items[0].Equipped=false;
        auto Ack=Event(TEXT("inventory_acquired"),Item);Ack->SetStringField(TEXT("source_item"),Item);
        Ack->SetStringField(TEXT("from"),Net.PlayerId);Ack->SetStringField(TEXT("owner"),Recipient);
        Ack->SetNumberField(TEXT("status"),54);Net.Handle(Ack);
        TestTrue(TEXT("Rejected gift preserves inventory"),Net.OwnsInventoryItem(Item));
        Ack->SetNumberField(TEXT("status"),0);Ack->SetStringField(TEXT("id"),TEXT("9223372036854777740"));Net.Handle(Ack);
        TestTrue(TEXT("Split transfer preserves original stack"),Net.OwnsInventoryItem(Item));
        Ack->SetStringField(TEXT("id"),Item);Net.Handle(Ack);Net.Handle(Ack);Net.Handle(Event(TEXT("inventory_remove"),Item));
        TestFalse(TEXT("Confirmed whole gift releases ownership once"),Net.OwnsInventoryItem(Item));
        TestTrue(TEXT("Confirmed transfer leaves no phantom inventory row"),Mode->Characters.Active()->Items.IsEmpty());
        TestTrue(TEXT("Transfer never echoes another request"),Read().IsEmpty());
        // Native drops may consist only of Position after the cached bag
        // CreateObject. Exercise both orders of physics and inventory notices.
        Create->SetNumberField(TEXT("entity"),0x47001745);
        auto Visual=MakeShared<FJsonObject>();Visual->SetNumberField(TEXT("did"),0x1f0002ae);
        Create->SetObjectField(TEXT("visual"),Visual);Create->SetNumberField(TEXT("entity"),0x470007ed);
        Create->SetNumberField(TEXT("instance"),0);Create->SetNumberField(TEXT("position_stamp"),10);
        Net.Handle(Bag);Net.Handle(Create);
        TestFalse(TEXT("Bag visual is cached without spawning it"),Net.Objects[Item]->Actor.IsValid());
        Net.Handle(Event(TEXT("inventory_remove"),Item));
        TestFalse(TEXT("Inventory removal alone never invents a world placement"),Net.Objects[Item]->Actor.IsValid());
        auto Position=Event(TEXT("position"),Item);Position->SetNumberField(TEXT("instance"),0);
        Position->SetNumberField(TEXT("position_stamp"),11);Position->SetNumberField(TEXT("cell"),Net.Cell);
        Position->SetArrayField(TEXT("position"),{MakeShared<FJsonValueNumber>(1),MakeShared<FJsonValueNumber>(2),MakeShared<FJsonValueNumber>(3)});
        auto CheckGround=[&](){const auto& Obj=*Net.Objects[Item];
            TestTrue(TEXT("Dropped item has world placement and no parent"),Obj.Placed && Obj.Parent.IsEmpty());
            if(TestTrue(TEXT("Drop renders the actual cached DAT model"),Obj.Actor.IsValid() && Obj.Model.IsValid())){
                TestTrue(TEXT("Dropped model contains geometry"),Obj.Actor->GetComponentsBoundingBox(true).IsValid!=0);
                TestTrue(TEXT("Drop uses server world coordinates"),Obj.Actor->GetActorLocation().Equals(AC2::BlockOrigin(Net.Cell>>16)+FVector(100,200,300)));
            }
            TestFalse(TEXT("World item is no longer owned"),Net.OwnsInventoryItem(Item));
        };
        Net.Handle(Position);CheckGround();
        auto Contain=Event(TEXT("contain"),Item);Contain->SetNumberField(TEXT("instance"),0);
        Contain->SetNumberField(TEXT("position_stamp"),12);Net.Handle(Contain);Net.Handle(Bag);
        TestFalse(TEXT("Picking up removes the world model"),Net.Objects[Item]->Actor.IsValid());
        Net.Handle(Position);Position->SetNumberField(TEXT("position_stamp"),12);Net.Handle(Position);
        TestFalse(TEXT("Older and duplicate positions cannot resurrect a picked-up item"),Net.Objects[Item]->Actor.IsValid());
        Position->SetNumberField(TEXT("instance"),1);Position->SetNumberField(TEXT("position_stamp"),13);Net.Handle(Position);
        TestTrue(TEXT("Different instance cannot release inventory"),Net.OwnsInventoryItem(Item));
        Position->SetNumberField(TEXT("instance"),0);Net.Handle(Position);CheckGround();
        const auto GroundActor=Net.Objects[Item]->Actor;
        Net.Handle(Position);Net.Handle(Event(TEXT("inventory_remove"),Item));
        TestTrue(TEXT("Duplicate position and late bag removal preserve the world actor"),Net.Objects[Item]->Actor==GroundActor);
        // A complete world create can also arrive before its bag removal.
        Net.Handle(Bag);Create->SetStringField(TEXT("container"),TEXT("0"));
        Create->SetObjectField(TEXT("placement"),Position);Create->SetNumberField(TEXT("position_stamp"),14);
        Net.Handle(Create);CheckGround();
        // Recreating the item in a container must clear the old world pose.
        Create->RemoveField(TEXT("placement"));Create->SetStringField(TEXT("container"),Net.PlayerId);
        Net.Handle(Create);TestFalse(TEXT("Container create cannot leave an old ground mesh"),Net.Objects[Item]->Actor.IsValid());
        TestTrue(TEXT("Container create restores inventory ownership"),Net.OwnsInventoryItem(Item));
        Contain->SetNumberField(TEXT("position_stamp"),0xffff);Net.Objects[Item]->PositionStamp=0xfffe;Net.Handle(Contain);
        Position->SetNumberField(TEXT("position_stamp"),0);Net.Handle(Position);CheckGround();
        TestTrue(TEXT("World lifecycle does not send speculative requests"),Read().IsEmpty());
        // Follow the journal instructions through the real inventory double-click
        // and world click handlers, including a stale selection from combat.
        FString CatalogError;
        TestTrue(TEXT("Load active DAT catalogue"),Mode->CharacterCatalog.Open(Mode->DatDirectory,CatalogError));
        const uint32 Glyph=Icefire?0x47001aedu:0x47001582u;
        const FString PortalId=TEXT("9223372036854775951"),GlyphId=TEXT("9223372036854775952");
        Bag->SetArrayField(TEXT("items"),{MakeShared<FJsonValueString>(GlyphId)});Net.Handle(Bag);
        auto GlyphCreate=Event(TEXT("object"),GlyphId);GlyphCreate->SetStringField(TEXT("container"),Net.PlayerId);
        GlyphCreate->SetNumberField(TEXT("entity"),Glyph);Net.Handle(GlyphCreate);
        auto* Pawn=World->SpawnActor<AAC2Explorer>();PC->Possess(Pawn);
        // Captured item transfer drives the player toward the recipient, then sends
        // a stop before granting the rewards. Movement alone cannot change the bag.
        auto Destination=MakeUnique<FAC2Network::FObject>();
        Destination->Placed=true;Destination->Goal=Pawn->GetActorLocation()+FVector(650,0,0);
        Net.Objects.Add(Recipient,MoveTemp(Destination));
        auto Approach=Event(TEXT("interaction_approach"),{});
        Approach->SetStringField(TEXT("target"),Recipient);Approach->SetNumberField(TEXT("distance"),2);
        Approach->SetNumberField(TEXT("speed"),1);Approach->SetBoolField(TEXT("turn"),true);
        Net.NeedsPlacement=false;Pawn->SetHeld(false);
        Net.Handle(Approach);Net.TickInteractionApproach(Pawn,.016f);
        TestTrue(TEXT("Server approach adds forward character movement"),Pawn->ConsumeMovementInputVector().X>0);
        {
            // Both DATs give the Drudge a 0.707107 m radius, 1.884935 m height
            // and 1.2 visual scale. Only instance Z scales its range cylinder.
            auto& Target=*Net.Objects[Recipient];
            auto DrudgeVisual=MakeShared<FJsonObject>();
            DrudgeVisual->SetNumberField(TEXT("did"),0x1f000036);
            DrudgeVisual->SetArrayField(TEXT("scale"),{MakeShared<FJsonValueNumber>(2.),MakeShared<FJsonValueNumber>(1.),MakeShared<FJsonValueNumber>(.5)});
            Net.ApplyVisual(Target,DrudgeVisual,false);
            double Radius=0.,Height=0.;
            TestTrue(TEXT("Scaled interaction dimensions from the DAT"),Target.Model &&
                Target.Model->InteractionCylinder(Radius,Height) &&
                FMath::IsNearlyEqual(Radius,42.4264,.01) && FMath::IsNearlyEqual(Height,113.0961,.01));
            const auto* Capsule=Pawn->GetCapsuleComponent();
            const FVector Feet=Pawn->GetActorLocation()-FVector(0,0,Capsule->GetScaledCapsuleHalfHeight());
            const double Limit=200.+Capsule->GetScaledCapsuleRadius()+42.4264;
            Target.Goal=Feet+FVector(Limit-1,0,0);
            Net.TickInteractionApproach(Pawn,.016f);
            TestTrue(TEXT("Both cylinders count toward reach"),Pawn->ConsumeMovementInputVector().IsNearlyZero());
            Target.Goal=Feet+FVector(Limit+1,0,0);
            Net.TickInteractionApproach(Pawn,.016f);
            TestTrue(TEXT("One centimetre beyond reach still walks"),Pawn->ConsumeMovementInputVector().X>0);
            Target.Goal=Feet+FVector(Limit-1,0,-213.);
            Net.TickInteractionApproach(Pawn,.016f);
            TestTrue(TEXT("Vertical gap uses target setup height"),Pawn->ConsumeMovementInputVector().X>0);
            Target.Goal=Feet+FVector(Limit-1,0,0);
            Approach->SetBoolField(TEXT("cylinders"),false);
            Net.Handle(Approach);Net.TickInteractionApproach(Pawn,.016f);
            TestTrue(TEXT("Point distance ignores both cylinders"),Pawn->ConsumeMovementInputVector().X>0);
            Approach->SetBoolField(TEXT("cylinders"),true);
            Net.Handle(Approach);
            if(Target.Actor.IsValid())Target.Actor->Destroy();
            Target.Model.Reset();
            Target.Scale=FVector::OneVector;
        }
        Net.Objects[Recipient]->Goal=Pawn->GetActorLocation()+FVector(0,100,0);
        Net.TickInteractionApproach(Pawn,.016f);
        TestTrue(TEXT("Within use range the player turns without walking"),Pawn->ConsumeMovementInputVector().IsNearlyZero() && Pawn->GetActorRotation().Yaw>0);
        Net.Handle(Event(TEXT("interaction_approach"),{}));
        Net.Objects[Recipient]->Goal=Pawn->GetActorLocation()+FVector(650,0,0);
        Net.TickInteractionApproach(Pawn,.016f);
        TestTrue(TEXT("Server stop clears the approach"),Net.ApproachTarget.IsEmpty() && Pawn->ConsumeMovementInputVector().IsNearlyZero());
        Net.Objects[Recipient]->Goal=Pawn->GetActorLocation()-FVector(650,0,0);
        Net.Handle(Approach);Net.TickInteractionApproach(Pawn,.016f);
        TestTrue(TEXT("Turn before walking to a target behind the player"),Pawn->ConsumeMovementInputVector().IsNearlyZero());
        Approach->SetNumberField(TEXT("fail"),3);
        Net.Handle(Approach);Net.TickInteractionApproach(Pawn,.016f);
        TestTrue(TEXT("Fail distance cancels without sending a use"),Net.CancelApproachPending && Net.ApproachTarget.IsEmpty());
        Approach->RemoveField(TEXT("fail"));
        Net.Handle(Approach);Net.Objects.Remove(Recipient);Net.TickInteractionApproach(Pawn,.016f);
        TestTrue(TEXT("Removed interaction target cancels movement"),Net.ApproachTarget.IsEmpty() && Pawn->ConsumeMovementInputVector().IsNearlyZero());
        {
            auto Path=Event(TEXT("interaction_approach"),{});
            Path->SetNumberField(TEXT("distance"),2);
            Path->SetNumberField(TEXT("speed"),1);
            auto Point=[](double X){
                auto Pose=MakeShared<FJsonObject>();
                Pose->SetNumberField(TEXT("cell"),1);
                Pose->SetArrayField(TEXT("position"),{MakeShared<FJsonValueNumber>(X),MakeShared<FJsonValueNumber>(0.),MakeShared<FJsonValueNumber>(0.)});
                return MakeShared<FJsonValueObject>(Pose);
            };
            Path->SetArrayField(TEXT("path"),{Point(0.),Point(8.)});
            Pawn->SetActorRotation(FRotator::ZeroRotator);
            Net.Handle(Path);
            Net.TickInteractionApproach(Pawn,.016f);
            Net.TickInteractionApproach(Pawn,.016f);
            TestTrue(TEXT("Position command advances through waypoints"),Net.ApproachIndex==1 && Pawn->ConsumeMovementInputVector().X>0);
            Net.Handle(Event(TEXT("interaction_approach"),{}));
            TestTrue(TEXT("Stop clears position paths"),Net.ApproachPath.IsEmpty());
            const auto& Controllers=Mode->CharacterCatalog.SliderControllers;
            TestTrue(TEXT("DAT distinguishes player input and network tracks"),
                Controllers.Contains(0x40000007) && Controllers.FindRef(0x40000007)==0 && Controllers.FindRef(0x4000001d)==1);
            const FString Remote=TEXT("9313444029402382329");
            auto Slider=Event(TEXT("slider"),Remote);
            auto Avatar=MakeUnique<FAC2Network::FObject>();Avatar->Instance=5;
            Net.Objects.Add(Remote,MoveTemp(Avatar));
            Slider->SetNumberField(TEXT("instance"),4);Slider->SetNumberField(TEXT("slider"),0x40000007);
            Slider->SetNumberField(TEXT("value"),.5);Net.Handle(Slider);
            TestFalse(TEXT("Stale slider ignored"),Net.Objects[Remote]->Sliders.IsValid());
            Slider->SetNumberField(TEXT("instance"),5);Net.Handle(Slider);
            TestTrue(TEXT("Remote slider accepted"),Net.Objects[Remote]->Sliders &&
                Net.Objects[Remote]->Sliders->Value(0x40000007,0)==.5f);
            const FString LocalId=Net.PlayerId;
            Net.PlayerId=Remote;
            Slider->SetNumberField(TEXT("value"),.75);Net.Handle(Slider);
            TestEqual(TEXT("Local look is owned by the player"),Net.Objects[Remote]->Sliders->Value(0x40000007,0),.5f);
            Slider->SetNumberField(TEXT("slider"),0x4000001d);Net.Handle(Slider);
            TestEqual(TEXT("Server controls player weenie sliders"),Net.Objects[Remote]->Sliders->Value(0x4000001d,0),.75f);
            Net.PlayerId=LocalId;Net.Objects.Remove(Remote);
        }
        Mode->Stream=MakeUnique<FAC2WorldStream>();Mode->Stream->Radius=0;
        TestTrue(TEXT("Open world visibility"),Mode->Stream->Open(World,Mode->DatDirectory,CatalogError));
        Net.Cell=0x77b80001;
        const FVector Focus=AC2::BlockOrigin(Net.Cell>>16)+FVector(8000,8000,200000);
        Pawn->SetActorLocation(Focus);
        const double Deadline=FPlatformTime::Seconds()+20;
        while(!Mode->CellVisible(Net.Cell) && FPlatformTime::Seconds()<Deadline){Mode->Stream->Tick(Focus);FPlatformProcess::Sleep(.001f);}
        auto Portal=MakeUnique<FAC2Network::FObject>();Portal->Goal=Focus+FVector(100,0,0);Portal->Placed=true;Portal->Cell=Net.Cell;
        auto PortalVisual=MakeShared<FJsonObject>();PortalVisual->SetNumberField(TEXT("did"),0x1f00031e);
        Net.ApplyVisual(*Portal,PortalVisual,false);
        Net.Objects.Add(PortalId,MoveTemp(Portal));
        const auto& Gate=*Net.Objects[PortalId];
        if(TestTrue(TEXT("Native portal with startup effects is present"),Gate.Actor.IsValid() && Gate.Model && Gate.Model->HasStartupEffects())){
            TInlineComponentArray<UProceduralMeshComponent*> Hulls(Gate.Actor.Get());
            for(auto* Hull:Hulls)Hull->SetVisibility(false);
            bool Picked=false;
            for(auto* Hull:Hulls){
                for(int32 S=0;S<Hull->GetNumSections() && !Picked;++S){
                    const auto* Part=Hull->GetProcMeshSection(S);if(!Part)continue;
                    for(int32 I=0;I+2<Part->ProcIndexBuffer.Num() && !Picked;I+=3){
                        FVector A[3];
                        for(int32 V=0;V<3;++V)A[V]=Hull->GetComponentTransform().TransformPosition(Part->ProcVertexBuffer[Part->ProcIndexBuffer[I+V]].Position);
                        const FVector Normal=FVector::CrossProduct(A[1]-A[0],A[2]-A[0]).GetSafeNormal();
                        if(!Normal.IsNearlyZero())for(double Side:{-1.,1.})
                            Picked|=Net.WorldTargetAtRay((A[0]+A[1]+A[2])/3+Normal*(20*Side),-Normal*Side)==PortalId;
                    }
                }
            }
            TestTrue(TEXT("Clicking the effect-only portal hull selects the gate"),Picked);
            TestFalse(TEXT("The portal hull does not block the pawn"),Gate.Solid);
        }
        Net.TargetId=TEXT("stale-drudge");
        UI->Tick(G,FPlatformTime::Seconds(),.016f);
        if(const auto* GlyphCell=UI->Buttons.Find(TEXT("Cell0"))){
            const FVector2D Start((GlyphCell->Left+GlyphCell->Right)*.5,(GlyphCell->Top+GlyphCell->Bottom)*.5);
            const FVector2D ScreenPoint=G.LocalToAbsolute(Start*UI->Scale);
            const FPointerEvent Double(0,ScreenPoint,ScreenPoint,{EKeys::LeftMouseButton},EKeys::LeftMouseButton,0,FModifierKeysState());
            Read();UI->OnMouseButtonDoubleClick(G,Double);
            TestTrue(TEXT("Backpack double click waits for a world target"),Net.AwaitingItemTarget());
            TestFalse(TEXT("Old selection did not receive glyph use"),Read().Contains(TEXT("\"command\":\"use\"")));
            UI->Mouse=FVector2D(800,160);UI->WorldNameRects.Reset();
            UI->WorldClick(EKeys::LeftMouseButton,false);
            TestTrue(TEXT("Empty ground keeps targeting and sends nothing"),Net.AwaitingItemTarget() && Read().IsEmpty());
            UI->WorldNameRects.Add(PortalId,FSlateRect(780,140,820,180));
            UI->WorldClick(EKeys::LeftMouseButton,false);
            TSharedPtr<FJsonObject> Applied;
            if(TestTrue(TEXT("Exactly one targeted use"),FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(Read()),Applied))){
                TestEqual(TEXT("Use glyph"),Applied->GetStringField(TEXT("item")),GlyphId);
                TestEqual(TEXT("On the clicked portal"),Applied->GetStringField(TEXT("target")),PortalId);
            }
            TestFalse(TEXT("Targeting consumed"),Net.AwaitingItemTarget());
            UI->WorldClick(EKeys::LeftMouseButton,true);
            TestTrue(TEXT("Double click does not activate portal a second time"),Read().IsEmpty());
            UI->OnMouseButtonDoubleClick(G,Double);UI->Mouse=FVector2D(800,160);UI->WorldClick(EKeys::RightMouseButton,false);
            TestFalse(TEXT("Right-click cancels"),Net.AwaitingItemTarget());
            UI->OnMouseButtonDoubleClick(G,Double);Net.Handle(Event(TEXT("inventory_remove"),GlyphId));
            TestFalse(TEXT("A lost glyph cannot be applied"),Net.AwaitingItemTarget());
        }else AddError(TEXT("Glyph missing from backpack grid"));
        if (Icefire)
        {
            // Exercise the player-shareable file with the same bridge messages as a
            // delayed reply, including a split pickup and a different UI selection.
            Net.ShelterPending.Reset();
            Net.ShelterLogFile.Reset();
            Net.ShelterSequence = 0;
            Net.DirectLogin = true;
            // The synthetic world objects below bypass the CreateObject DAT load.
            Mode->CharacterCatalog.LoadNetworkItem(Mode->DatDirectory, Tool);
            Mode->CharacterCatalog.LoadNetworkItem(Mode->DatDirectory, Scout);
            Net.Locale = MakeUnique<FAC2DatArchive>();
            TestTrue(TEXT("Open the Icefire dialogue table"), Net.Locale->Open(Mode->DatDirectory / TEXT("local_English.dat"), 3, CatalogError));
            Net.Cell = 0x0299010b;
            Net.Quests.Reset();
            FAC2Network::FQuest Objective;
            Objective.Id = 0x40000088; Objective.Status = 0x10000000; Objective.Phase = 3; Objective.ShelterHold = true;
            Net.Quests.Add(Objective);
            const FString SourceTool = TEXT("18446744073709551000"), BagTool = TEXT("18446744073709551001");
            for (const FString& IID : {SourceTool, BagTool})
            {
                auto Entry = MakeUnique<FAC2Network::FObject>();
                Entry->Entity = Tool;
                Net.Objects.Add(IID, MoveTemp(Entry));
            }
            auto GiftTarget = MakeUnique<FAC2Network::FObject>();
            GiftTarget->Placed = true; GiftTarget->Entity = Scout; GiftTarget->Actor = World->SpawnActor<AActor>();
            Net.Objects.Add(Recipient, MoveTemp(GiftTarget));
            Net.LootContainer = Corpse;
            Net.LootItems = {SourceTool};
            Net.TakeLoot(SourceTool); // request 1
            auto Talk = MakeShared<FJsonObject>();
            Talk->SetStringField(TEXT("command"), TEXT("use"));
            Talk->SetStringField(TEXT("item"), Recipient); Talk->SetStringField(TEXT("target"), TEXT("0"));
            Net.Send(Talk); // request 2 is in flight when 57 arrives for request 1
            Net.CloseLoot();
            auto Usage = Event(TEXT("error"), {});
            Usage->SetNumberField(TEXT("code"), 57);
            Usage->SetStringField(TEXT("item"), SourceTool); Usage->SetStringField(TEXT("target"), TEXT("0"));
            auto UsageText = MakeShared<FJsonObject>();
            UsageText->SetNumberField(TEXT("table"),0x25000014); UsageText->SetNumberField(TEXT("key"),0xc88e374b);
            Usage->SetObjectField(TEXT("text"), UsageText);
            Net.Handle(Usage);
            Net.LootContainer = Corpse; Net.LootItems = {SourceTool};
            Net.TakeLoot(SourceTool); // request 3
            auto Moved = Event(TEXT("inventory_acquired"), BagTool);
            Moved->SetNumberField(TEXT("status"), 0); Moved->SetNumberField(TEXT("slot"), 0);
            Moved->SetStringField(TEXT("source_item"), SourceTool);
            Moved->SetStringField(TEXT("from"), Corpse); Moved->SetStringField(TEXT("owner"), Net.PlayerId);
            Net.Handle(Moved);
            Net.CloseLoot();
            Net.Quests[0].Phase = 4;
            const int32 Row = Mode->Characters.Active()->Items.IndexOfByPredicate([&](const auto& I){return I.NetworkId == BagTool;});
            if (TestTrue(TEXT("Split pickup supplies the gift row"), Row != INDEX_NONE))
            {
                Net.TargetId = StoneId;
                Net.GiveItem(Row, Recipient); // request 4
                Net.LootContainer = StoneId; Net.Quests[0].Phase = 5;
                Moved->SetStringField(TEXT("source_item"), BagTool); Moved->SetStringField(TEXT("from"), Net.PlayerId);
                Moved->SetStringField(TEXT("owner"), Recipient); Moved->SetNumberField(TEXT("status"),1047);
                Moved->RemoveField(TEXT("owner"));
                Net.Handle(Moved); // Partial echo must leave the request available for a full reply.
                Moved->SetStringField(TEXT("owner"), Recipient);
                Net.Handle(Moved);
                Net.GiveItem(Row, Recipient); // local refusal 5, no IPC
                Net.Quests[0].Phase = 4;
                Net.GiveItem(Row, Recipient); // request 6, server rejects the approach to this recipient
                Usage->SetStringField(TEXT("item"), BagTool); Usage->SetStringField(TEXT("target"), Recipient);
                Net.Handle(Usage);
                Net.GiveItem(Row, Recipient); Net.GiveItem(Row, Recipient); // requests 7 and 8
                Net.Handle(Moved);
                Moved->SetStringField(TEXT("owner"), StoneId); Net.Handle(Moved); // conflicting destination
            }
            auto Chat = Event(TEXT("chat"), {});
            auto Message = MakeShared<FJsonObject>();
            Chat->SetObjectField(TEXT("text"), Message);
            Message->SetNumberField(TEXT("table"),0x25002884);
            Message->SetNumberField(TEXT("key"),0x63691d8f);
            Net.Handle(Chat);
            Message->RemoveField(TEXT("table")); Message->RemoveField(TEXT("key"));
            Message->SetStringField(TEXT("literal"),TEXT("Server Error: a0f5bca8-2dca-401e-b3bf-cd932f6532ea. Relog if client becomes unstable."));
            Net.Handle(Chat);
            Message->SetStringField(TEXT("literal"),TEXT("private-test-chat"));
            Net.Handle(Chat);
            TArray<FString> Lines;
            TestTrue(TEXT("Trace persisted to the player's log directory"),FFileHelper::LoadFileToStringArray(Lines,*Net.ShelterLogFile));
            auto Has = [&](std::initializer_list<FString> Fields)
            {
                return Lines.ContainsByPredicate([&](const FString& Line)
                {
                    for (const FString& Field : Fields) if (!Line.Contains(Field)) return false;
                    return true;
                });
            };
            TestTrue(TEXT("Pickup preserves exact 64-bit IDs and send-time phase"), Has({TEXT("request=1 action=take_item"), TEXT("phase=3"), SourceTool,
                TEXT("from_container=")+Corpse, TEXT("to_container=")+Net.PlayerId}));
            TestTrue(TEXT("57 identifies the original pickup after closing the corpse"),Has({TEXT("code=57 match=unique requests=1 "),SourceTool,TEXT("text_key=C88E374B")}));
            TestTrue(TEXT("Split result connects the original tool to the backpack IID"),Has({TEXT("code=0 match=unique requests=3 "),TEXT("id=")+BagTool,TEXT("source_item=")+SourceTool}));
            TestTrue(TEXT("Hand-in snapshots the actual recipient, bag and quest phase"),Has({TEXT("request=4 action=give_item quest=40000088 phase=4"),BagTool,
                TEXT("item_did=47001AF1"),TEXT("from_container=")+Net.PlayerId,TEXT("to_container=")+Recipient,TEXT("scout=")+Recipient,TEXT("target_did=47002E03"),TEXT("recipient_type=0002004F")}));
            TestTrue(TEXT("Delayed 1047 retains both ownership endpoints and current phase"),Has({TEXT("event=inventory_acquired code=1047 match=unique requests=4 "),
                TEXT("phase=5"),TEXT("from=")+Net.PlayerId,TEXT("owner=")+Recipient}));
            TestTrue(TEXT("Local rejection is identifiable"), Has({TEXT("local_refusal request=5"),TEXT("reason=hand_in_completed")}));
            TestTrue(TEXT("Incomplete reply never consumes an exact match"),Has({TEXT("code=1047 match=partial requests=4 ")}));
            TestTrue(TEXT("Usage rejection naming the tool and Scout matches that gift"),Has({TEXT("code=57 match=unique requests=6 "),TEXT("target=")+Recipient}));
            TestTrue(TEXT("Identical concurrent requests remain ambiguous"),Has({TEXT("code=1047 match=ambiguous requests=7,8 ")}));
            TestTrue(TEXT("Conflicting server IDs are recorded unassigned"),Has({TEXT("code=1047 match=unmatched"),TEXT("owner=")+StoneId}));
            TestTrue(TEXT("Guard referral recorded by DAT key"),Has({TEXT("event=scout_dialogue outcome=guard_referral"),TEXT("text_key=63691D8F"),TEXT("Shelter Guard")}));
            TestTrue(TEXT("GUID-only notice stays unattributed"),Has({TEXT("guid=a0f5bca8-2dca-401e-b3bf-cd932f6532ea match=unattributed")}));
            TestFalse(TEXT("Ordinary chat is absent from the diagnostic"),Has({TEXT("private-test-chat")}));
        }
        PC->UnPossess();Mode->Stream.Reset();
        FPlatformProcess::ClosePipe(Commands,Net.Write);Net.Write=nullptr;
    }
    Mode->Network.Reset();World->DestroyWorld(false);GEngine->DestroyWorldContext(World);return true;
}
#endif
