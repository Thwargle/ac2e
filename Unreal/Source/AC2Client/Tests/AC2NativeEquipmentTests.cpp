#include "AC2Network.h"
#include "AC2GameMode.h"
#include "Engine/Engine.h"
#include "Engine/GameInstance.h"
#include "Engine/World.h"
#include "GameFramework/WorldSettings.h"
#include "Misc/AutomationTest.h"

#if WITH_DEV_AUTOMATION_TESTS
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FAC2NativeEquipmentTest,"AC2.Network.NativeEquipmentLifecycle",
    EAutomationTestFlags::EditorContext|EAutomationTestFlags::EngineFilter)
bool FAC2NativeEquipmentTest::RunTest(const FString&)
{
    const auto Init=UWorld::InitializationValues().AllowAudioPlayback(false).RequiresHitProxies(false)
        .CreateNavigation(false).CreateAISystem(false).ShouldSimulatePhysics(false).CreateFXSystem(false);
    auto* World=UWorld::CreateWorld(EWorldType::Game,false,NAME_None,nullptr,true,ERHIFeatureLevel::Num,&Init);
    GEngine->CreateNewWorldContext(EWorldType::Game).SetCurrentWorld(World);
    World->SetGameInstance(NewObject<UGameInstance>(GEngine));
    World->GetWorldSettings()->DefaultGameMode=AAC2GameMode::StaticClass();World->SetGameMode(FURL());
    World->InitializeActorsForPlay(FURL());auto* Mode=World->GetAuthGameMode<AAC2GameMode>();
    Mode->DatDirectory=AC2::ResolveDatDirectory(TEXT(""));FString Error;
    TestTrue(TEXT("Load equipment catalogue"),Mode->CharacterCatalog.Open(Mode->DatDirectory,Error));
    const FString PlayerId=TEXT("2305843009213693994"),ItemId=TEXT("9223372036854775850");
    FAC2CharacterProfile Profile;Profile.Id=PlayerId;Mode->Characters.Characters.Add(Profile);Mode->Characters.ActiveId=PlayerId;
    {
        FAC2Network Net(Mode);Net.PlayerId=PlayerId;Net.Phase=TEXT("world");
        auto Event=[&](const TCHAR* Type,const FString& Id){auto J=MakeShared<FJsonObject>();
            J->SetStringField(TEXT("event"),Type);J->SetStringField(TEXT("id"),Id);J->SetNumberField(TEXT("instance"),0);return J;};
        Net.Handle(Event(TEXT("object"),PlayerId));
        auto Inventory=Event(TEXT("inventory"),PlayerId);
        Inventory->SetArrayField(TEXT("items"),{MakeShared<FJsonValueString>(ItemId)});
        Inventory->SetArrayField(TEXT("equipment"),{});Net.Handle(Inventory);
        auto Create=Event(TEXT("object"),ItemId);Create->SetStringField(TEXT("container"),PlayerId);
        Create->SetNumberField(TEXT("entity"),0x470007ed);auto Visual=MakeShared<FJsonObject>();
        Visual->SetNumberField(TEXT("did"),0x1f0002ae);Create->SetObjectField(TEXT("visual"),Visual);Net.Handle(Create);
        TestEqual(TEXT("Bag item is retained"),Mode->Characters.Active()->Items.Num(),1);
        TestFalse(TEXT("Bag item has no world mesh"),Net.Objects[ItemId]->Actor.IsValid());
        FAC2AssetLibrary Art;
        if (TestTrue(TEXT("Open the installed DAT for the robe icon"),Art.Open(Mode->DatDirectory,Error)))
        {
            bool FoundRobe=false;
            for (auto Pair : {TPair<uint32,uint32>(0x1f000856,0x41005fb5),TPair<uint32,uint32>(0x1f0014f4,0x4100495b)})
            {
                const auto Base=Art.IconLayers(Pair.Key);
                if (!Base.ContainsByPredicate([&](const auto& L){return L.Layer==2000 && L.Image==Pair.Value;})) continue;
                FoundRobe=true;
                auto Update=Event(TEXT("visual"),ItemId);
                auto Changed=MakeShared<FJsonObject>();
                Changed->SetNumberField(TEXT("did"),Pair.Key);
                auto Tint=MakeShared<FJsonObject>();
                Tint->SetNumberField(TEXT("layer"),2000);Tint->SetNumberField(TEXT("image"),0);
                Tint->SetNumberField(TEXT("color"),0xff927153u);
                Changed->SetArrayField(TEXT("icons"),{MakeShared<FJsonValueObject>(Tint)});
                Update->SetObjectField(TEXT("visual"),Changed);Net.Handle(Update);
                const auto Layers=Net.ItemIconLayers(ItemId,Art);
                TestTrue(TEXT("The live robe tint preserves its DAT foreground image"),
                    Layers.ContainsByPredicate([&](const auto& L){return L.Layer==2000 && L.Image==Pair.Value && L.Color==0xff927153u;}));
                TestEqual(TEXT("Owned item follows the appearance update"),Mode->Characters.Active()->Items[0].Visual,Pair.Key);
                Create->SetNumberField(TEXT("icon"),Pair.Value);
                Net.Handle(Create);
                TestEqual(TEXT("Flat icon comes from the specific item"),Net.ItemIcon(ItemId),Pair.Value);
                break;
            }
            TestTrue(TEXT("Installed profile supplies Tumerok Robe artwork"),FoundRobe);
        }
        auto Parent=Event(TEXT("parent"),ItemId);Parent->SetStringField(TEXT("parent"),PlayerId);
        Parent->SetNumberField(TEXT("parent_instance"),0);Parent->SetNumberField(TEXT("position_stamp"),1);
        Parent->SetNumberField(TEXT("holding"),4);Net.Handle(Parent);
        TestTrue(TEXT("Native Parent builds the cached bag visual"),Net.Objects[ItemId]->Actor.IsValid());
        TestEqual(TEXT("Native holding point survives"),Net.Objects[ItemId]->Holding,4u);
        auto Equip=Event(TEXT("inventory_result"),ItemId);Equip->SetNumberField(TEXT("equipped"),64);Equip->SetNumberField(TEXT("status"),0);Net.Handle(Equip);
        TestEqual(TEXT("Successful equip updates inventory"),Mode->Characters.Active()->Items[0].Equipped,64u);
        auto HeldPosition=Event(TEXT("position"),ItemId);
        HeldPosition->SetNumberField(TEXT("position_stamp"),2);Net.Handle(HeldPosition);
        TestTrue(TEXT("A held transform never moves the equipped item out of inventory"),
            Net.OwnsInventoryItem(ItemId) && Net.WornSlots.FindRef(ItemId)==64 && Net.Objects[ItemId]->Parent==PlayerId);
        auto Leave=Event(TEXT("world_leave"),ItemId);Leave->SetNumberField(TEXT("position_stamp"),3);Net.Handle(Leave);
        TestTrue(TEXT("LeaveWorld preserves inventory ownership"),Net.OwnsInventoryItem(ItemId));
        TestEqual(TEXT("LeaveWorld preserves item metadata"),Mode->Characters.Active()->Items.Num(),1);
        TestFalse(TEXT("LeaveWorld removes the world mesh"),Net.Objects[ItemId]->Actor.IsValid());
        Net.Handle(Parent);TestTrue(TEXT("Stale Parent cannot restore a sheathed weapon"),Net.Objects[ItemId]->Parent.IsEmpty());
        Equip->SetNumberField(TEXT("equipped"),0);Equip->SetNumberField(TEXT("slot"),0);Net.Handle(Equip);
        TestEqual(TEXT("Unequipped item returns to the bag"),Mode->Characters.Active()->Items[0].Equipped,0u);
        Parent->SetNumberField(TEXT("position_stamp"),4);Net.Handle(Parent);
        TestTrue(TEXT("Reequip restores the model without another CreateObject"),Net.Objects[ItemId]->Actor.IsValid());
        auto Detach=Event(TEXT("deparent"),ItemId);Detach->SetStringField(TEXT("parent"),PlayerId);
        Detach->SetNumberField(TEXT("parent_instance"),0);Detach->SetNumberField(TEXT("position_stamp"),5);Net.Handle(Detach);
        TestTrue(TEXT("DeParent detaches the child"),Net.Objects[ItemId]->Parent.IsEmpty());
        TestFalse(TEXT("Detached item waits for its world placement"),Net.Objects[ItemId]->Actor.IsValid());
        auto Contain=Event(TEXT("contain"),ItemId);Contain->SetNumberField(TEXT("position_stamp"),5);Net.Handle(Contain);
        TestTrue(TEXT("Contain after DeParent preserves the bag"),Net.OwnsInventoryItem(ItemId));
        TestEqual(TEXT("Contain keeps inventory metadata"),Mode->Characters.Active()->Items.Num(),1);
        Parent->SetNumberField(TEXT("position_stamp"),6);Net.Handle(Parent);
        TestTrue(TEXT("Reequip after Contain rebuilds the cached mesh"),Net.Objects[ItemId]->Actor.IsValid());
        Net.Handle(Event(TEXT("inventory_remove"),ItemId));
        TestTrue(TEXT("Actual inventory removal clears the bag"),Mode->Characters.Active()->Items.IsEmpty());
        TestFalse(TEXT("Actual inventory removal clears ownership"),Net.OwnsInventoryItem(ItemId));
        Net.Handle(Event(TEXT("remove"),ItemId));TestFalse(TEXT("Destruction clears the cached object"),Net.Objects.Contains(ItemId));
        Net.DirectLogin=true;
        void* Actions=nullptr;
        if(TestTrue(TEXT("Capture Icefire equipment and resurrection requests"),FPlatformProcess::CreatePipe(Actions,Net.Write,true))){
            auto* Character=Mode->Characters.Active();Character->Race=4;Character->Level=5;
            FAC2ItemDefinition Helm;Helm.Id=0x4700ffff;Helm.Slots=Helm.Preferred=1;Helm.Race=16;
            Mode->CharacterCatalog.Items.Add(Helm.Id,Helm);
            FAC2InventoryItem Item;Item.Definition=Helm.Id;Item.NetworkId=ItemId;Item.Cell=0;Character->Items.Add(Item);
            auto Read=[&]{return FPlatformProcess::ReadPipe(Actions);};
            Net.UseItem(0);TestTrue(TEXT("Tumerok cannot request an Empyrean helm"),Read().IsEmpty() && Mode->Notice.Contains(TEXT("race")));
            auto& Def=Mode->CharacterCatalog.Items[Helm.Id];Def.Race=4|1;Def.MinLevel=6;
            Net.UseItem(0);TestTrue(TEXT("Below-level equip stopped before sending"),Read().IsEmpty() && Mode->Notice.Contains(TEXT("level 6")));
            Character->Level=6;
            Net.UseItem(0,16);TestTrue(TEXT("Cannot drag a helm onto feet"),Read().IsEmpty());
            Net.UseItem(0,1);TestTrue(TEXT("Paper-doll drop specifies equipment location"),Read().Contains(TEXT("\"location\":1")));
            Net.UseItem(0);
            const auto Use=Read();
            TestTrue(TEXT("Double-click uses the item with no target"),Use.Contains(TEXT("\"use\"")) && Use.Contains(TEXT("\"target\":\"0\"")) && Use.Contains(ItemId));
            TestEqual(TEXT("Request waits for authoritative equip result"),Character->Items[0].Equipped,0u);
            Character->Items[0].Equipped=1;Def.Race=16;Net.UseItem(0);
            TestTrue(TEXT("Incompatible previously equipped item can be removed"),Read().Contains(TEXT("\"use\"")));
            Character->Items.Reset();
            auto Death=Event(TEXT("death"),PlayerId);Death->SetNumberField(TEXT("dead"),1);
            Net.Handle(Death);Net.Handle(Death);Net.Tick(.016f);
            const FString First=Read();
            TestTrue(TEXT("One lifestone request per death"),First.Contains(TEXT("resurrect")) &&
                First.Find(TEXT("resurrect"))==First.Find(TEXT("resurrect"),ESearchCase::IgnoreCase,ESearchDir::FromEnd));
            Net.Chat(TEXT("/resurrect"));Net.Recall();Net.Handle(Death);Net.Tick(.016f);
            TestFalse(TEXT("Duplicate death cannot loop resurrection"),Read().Contains(TEXT("resurrect")));
            Death->SetNumberField(TEXT("dead"),0);Net.Handle(Death);
            TestFalse(TEXT("Server controls revival"),Net.Dead);
            Death->SetNumberField(TEXT("dead"),1);Net.Handle(Death);
            Net.Chat(TEXT("/resurrect"));Net.Tick(.016f);Net.Recall();
            const FString Manual=Read();
            TestTrue(TEXT("An early manual return replaces the automatic request for a new death"),
                Manual.Contains(TEXT("resurrect")) && Manual.Find(TEXT("resurrect"))==Manual.Find(TEXT("resurrect"),ESearchCase::IgnoreCase,ESearchDir::FromEnd));
            Net.Time+=11;Net.Chat(TEXT("/resurrect"));
            TestTrue(TEXT("A still-dead player may retry after a lost response"),Read().Contains(TEXT("resurrect")));
            Death->SetNumberField(TEXT("dead"),0);Net.Handle(Death);
            Death->SetNumberField(TEXT("dead"),1);Net.Handle(Death);
            Death->SetNumberField(TEXT("dead"),0);Net.Handle(Death);Net.Tick(.016f);
            TestFalse(TEXT("Already revived before tick suppresses the request"),Read().Contains(TEXT("resurrect")));
            FPlatformProcess::ClosePipe(Actions,Net.Write);Net.Write=nullptr;
        }
        bool FoundRetailHelm=false;
        for(uint32 Did:{0x47000d21u,0x470037d7u}){
            Mode->CharacterCatalog.LoadNetworkItem(Mode->DatDirectory,Did);
            const auto* D=Mode->CharacterCatalog.Items.Find(Did);
            if(!D || D->Name!=TEXT("Banded Leather Helm"))continue;
            FoundRetailHelm=true;
            if(Did==0x47000d21u){
                TestEqual(TEXT("Icefire helm has an Empyrean race restriction"),D->Race,16u);
                TestTrue(TEXT("Icefire helm has native head slot"),(D->Slots|D->Preferred)&1u);
                TestTrue(TEXT("Icefire helm has native armor"),D->HasArmor && D->Armor==10);
                TestFalse(TEXT("Icefire DAT helm excludes Tumerok"),D->EquipError(1,4,50).IsEmpty());
            }
        }
        TestTrue(TEXT("Installed client resolves Banded Leather Helm by name"),FoundRetailHelm);
        // The same DID is a glyph in Legions and an unrelated item in Icefire.
        // Resolve the active archive's target count, never infer it from the DID.
        Mode->CharacterCatalog.LoadNetworkItem(Mode->DatDirectory,0x47001582u);
        const bool Stock=Mode->CharacterCatalog.Items.FindRef(0x47001582u).Name==TEXT("Menhir Glyph");
        for(uint32 Glyph : {Stock?0x47001582u:0x47001aedu, Stock?0x47003e42u:0x47001aecu}){
            Mode->CharacterCatalog.LoadNetworkItem(Mode->DatDirectory,Glyph);
            const auto* D=Mode->CharacterCatalog.Items.Find(Glyph);
            if(!TestTrue(TEXT("Native training glyph targets one object"),D && D->UseTargets==1))continue;
            TestEqual(TEXT("Training glyph name"),D->Name,
                      FString(Glyph==0x47003e42u || Glyph==0x47001aecu ? TEXT("Sundering Glyph") : TEXT("Menhir Glyph")));
            Mode->Characters.Active()->Items.Reset();
            FAC2InventoryItem Item;Item.Definition=Glyph;Item.NetworkId=ItemId;Mode->Characters.Active()->Items.Add(Item);
            void* Commands=nullptr;
            if(TestTrue(TEXT("Capture targeted use without connecting"),FPlatformProcess::CreatePipe(Commands,Net.Write,true))){
                Net.TargetId.Reset();Net.UseItem(0);
                TestTrue(TEXT("Glyph cannot send a targetless use"),FPlatformProcess::ReadPipe(Commands).IsEmpty());
                Net.TargetId=TEXT("9223372036854775851");Net.UseItem(0);
                const FString Sent=FPlatformProcess::ReadPipe(Commands);
                TestTrue(TEXT("Glyph request includes the selected portal"),Sent.Contains(TEXT("\"target\":\"9223372036854775851\"")));
                TestTrue(TEXT("Glyph request names the owned glyph"),Sent.Contains(TEXT("\"item\":\"9223372036854775850\"")));
                TestFalse(TEXT("Targeted use is not an equip request"),Sent.Contains(TEXT("equip")));
                FPlatformProcess::ClosePipe(Commands,Net.Write);Net.Write=nullptr;
            }
        }
    }
    World->DestroyWorld(false);GEngine->DestroyWorldContext(World);return true;
}
#endif
