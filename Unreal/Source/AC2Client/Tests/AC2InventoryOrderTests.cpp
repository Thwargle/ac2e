#include "AC2Network.h"
#include "AC2GameMode.h"
#include "Engine/Engine.h"
#include "Engine/GameInstance.h"
#include "Engine/World.h"
#include "GameFramework/WorldSettings.h"
#include "Misc/AutomationTest.h"

#if WITH_DEV_AUTOMATION_TESTS
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FAC2InventoryOrderTest,"AC2.Network.InventoryOrderingAndLifecycle",
    EAutomationTestFlags::EditorContext|EAutomationTestFlags::EngineFilter)
bool FAC2InventoryOrderTest::RunTest(const FString&)
{
    const auto Init=UWorld::InitializationValues().AllowAudioPlayback(false).RequiresHitProxies(false)
        .CreateNavigation(false).CreateAISystem(false).ShouldSimulatePhysics(false).CreateFXSystem(false);
    auto* World=UWorld::CreateWorld(EWorldType::Game,false,NAME_None,nullptr,true,ERHIFeatureLevel::Num,&Init);
    GEngine->CreateNewWorldContext(EWorldType::Game).SetCurrentWorld(World);
    World->SetGameInstance(NewObject<UGameInstance>(GEngine));
    World->GetWorldSettings()->DefaultGameMode=AAC2GameMode::StaticClass();World->SetGameMode(FURL());
    World->InitializeActorsForPlay(FURL());auto* Mode=World->GetAuthGameMode<AAC2GameMode>();
    FAC2CharacterProfile Profile;Profile.Id=TEXT("17");Mode->Characters.Characters.Add(Profile);Mode->Characters.ActiveId=Profile.Id;
    {
        FAC2Network Net(Mode);Net.PlayerId=Profile.Id;Net.Phase=TEXT("world");
        auto Event=[](const TCHAR* Type,const FString& Id){auto J=MakeShared<FJsonObject>();
            J->SetStringField(TEXT("event"),Type);J->SetStringField(TEXT("id"),Id);J->SetNumberField(TEXT("instance"),0);return J;};
        auto Cache=[&](const FString& Id){auto Obj=MakeUnique<FAC2Network::FObject>();Obj->Entity=0x470007ed;
            Obj->CachedVisual=MakeShared<FJsonObject>();Obj->CachedVisual->SetNumberField(TEXT("did"),0x1f0002ae);
            Net.Objects.Add(Id,MoveTemp(Obj));};
        auto Order=[&](const TArray<FString>& Ids){TestEqual(TEXT("Bag count"),Net.BagSlots.Num(),Ids.Num());
            for(int32 I=0;I<Ids.Num();++I){TestTrue(TEXT("Server bag identity"),Net.BagSlots.Contains(Ids[I]));
                TestEqual(TEXT("Server bag ordinal"),Net.BagSlots.FindRef(Ids[I]),I);}};
        // In the 2017 swap capture the old weapon returns to ordinal 1,
        // immediately followed by the new weapon's slot-64 completion.
        Cache(TEXT("old"));Cache(TEXT("new"));Cache(TEXT("a"));Cache(TEXT("b"));Cache(TEXT("loot"));
        auto Initial=Event(TEXT("inventory"),Profile.Id);
        Initial->SetArrayField(TEXT("items"),{MakeShared<FJsonValueString>(TEXT("a")),MakeShared<FJsonValueString>(TEXT("new")),MakeShared<FJsonValueString>(TEXT("b"))});
        auto Worn=MakeShared<FJsonObject>();Worn->SetStringField(TEXT("id"),TEXT("old"));Worn->SetNumberField(TEXT("slot"),64);
        Initial->SetArrayField(TEXT("equipment"),{MakeShared<FJsonValueObject>(Worn)});Net.Handle(Initial);
        auto Off=Event(TEXT("inventory_result"),TEXT("old"));Off->SetNumberField(TEXT("status"),0);
        Off->SetNumberField(TEXT("equipped"),0);Off->SetNumberField(TEXT("slot"),1);Net.Handle(Off);
        auto On=Event(TEXT("inventory_result"),TEXT("new"));On->SetNumberField(TEXT("status"),0);
        On->SetNumberField(TEXT("equipped"),64);Net.Handle(On);
        Order({TEXT("a"),TEXT("old"),TEXT("b")});
        TestTrue(TEXT("Only the newly equipped item occupies the hand"),Net.WornSlots.Num()==1 && Net.WornSlots.FindRef(TEXT("new"))==64);
        // Both native swap acknowledgments can arrive while a side pack is full.
        TArray<TSharedPtr<FJsonValue>> FullItems;
        for(int32 I=0;I<12;++I)FullItems.Add(MakeShared<FJsonValueString>(I==1?FString(TEXT("new")):FString::FromInt(I+100)));
        FullItems.Add(MakeShared<FJsonValueString>(TEXT("next pack")));
        auto Full=Event(TEXT("inventory"),Profile.Id);
        Full->SetArrayField(TEXT("items"),FullItems);
        TArray<TSharedPtr<FJsonValue>> Segments;
        for(int32 I=0;I<4;++I)
            Segments.Add(MakeShared<FJsonValueArray>(TArray<TSharedPtr<FJsonValue>>{MakeShared<FJsonValueNumber>(I?12:42),MakeShared<FJsonValueNumber>(I==1?12:I==2?1:0)}));
        Full->SetArrayField(TEXT("segments"),Segments);Full->SetArrayField(TEXT("equipment"),{MakeShared<FJsonValueObject>(Worn)});
        Net.Handle(Full);Off->SetNumberField(TEXT("slot"),43);Net.Handle(Off);Net.Handle(On);Net.Handle(On);
        TestEqual(TEXT("Swapping in a full side pack returns displaced gear to its slot"),Net.BagSlots.FindRef(TEXT("old")),43);
        TestEqual(TEXT("The adjacent pack keeps its first item"),Net.BagSlots.FindRef(TEXT("next pack")),54);
        TestEqual(TEXT("The full side pack keeps all twelve items"),Net.PackUsed(1),12);
        Net.Handle(Initial);Off->SetNumberField(TEXT("slot"),1);Net.Handle(Off);Net.Handle(On);
        auto Fail=Event(TEXT("inventory_result"),TEXT("b"));Fail->SetNumberField(TEXT("status"),57);
        Fail->SetNumberField(TEXT("equipped"),2);Net.Handle(Fail);
        auto Foreign=Event(TEXT("equipment"),TEXT("other"));Foreign->SetArrayField(TEXT("slots"),{});Net.Handle(Foreign);
        Order({TEXT("a"),TEXT("old"),TEXT("b")});
        TestTrue(TEXT("Rejection and another player's snapshot preserve all owned items"),
            Net.WornSlots.FindRef(TEXT("new"))==64 && Mode->Characters.Active()->Items.Num()==4);
        auto Bag=Event(TEXT("inventory"),Profile.Id);Bag->SetArrayField(TEXT("items"),
            {MakeShared<FJsonValueString>(TEXT("a")),MakeShared<FJsonValueString>(TEXT("b"))});
        Bag->SetArrayField(TEXT("equipment"),{});Net.Handle(Bag);
        TestEqual(TEXT("Snapshot adopts cached metadata"),Mode->Characters.Active()->Items.Num(),2);
        Net.LootContainer=TEXT("corpse");Net.LootItems={TEXT("loot")};Net.TakeLoot(TEXT("loot"));
        auto Contain=Event(TEXT("contain"),TEXT("loot"));Contain->SetNumberField(TEXT("position_stamp"),1);Net.Handle(Contain);
        TestTrue(TEXT("Contain before pickup keeps metadata"),Net.Objects.Contains(TEXT("loot")));
        auto Acquired=Event(TEXT("inventory_acquired"),TEXT("loot"));Acquired->SetStringField(TEXT("owner"),Profile.Id);
        Acquired->SetStringField(TEXT("from"),TEXT("corpse"));Acquired->SetStringField(TEXT("source_item"),TEXT("loot"));
        Acquired->SetNumberField(TEXT("slot"),1);Acquired->SetNumberField(TEXT("status"),0);Net.Handle(Acquired);Net.Handle(Acquired);
        Order({TEXT("a"),TEXT("loot"),TEXT("b")});
        TestTrue(TEXT("Pickup changes ownership without CreateObject"),Net.OwnsInventoryItem(TEXT("loot")));
        TestTrue(TEXT("Picked-up item leaves corpse"),Net.LootItems.IsEmpty());
        TestEqual(TEXT("No duplicate inventory rows"),Mode->Characters.Active()->Items.Num(),3);
        auto Equip=Event(TEXT("inventory_result"),TEXT("a"));Equip->SetNumberField(TEXT("equipped"),64);
        Equip->SetNumberField(TEXT("status"),0);Net.Handle(Equip);Net.Handle(Equip);
        Order({TEXT("loot"),TEXT("b")});
        Equip->SetNumberField(TEXT("equipped"),0);Equip->SetNumberField(TEXT("slot"),1);Net.Handle(Equip);Net.Handle(Equip);
        Order({TEXT("loot"),TEXT("a"),TEXT("b")});
        auto Move=Event(TEXT("inventory_result"),TEXT("loot"));Move->SetNumberField(TEXT("slot"),2);
        Move->SetNumberField(TEXT("status"),0);Net.Handle(Move);Net.Handle(Move);
        Order({TEXT("a"),TEXT("b"),TEXT("loot")});
        Acquired->SetStringField(TEXT("id"),TEXT("late"));Acquired->SetStringField(TEXT("source_item"),TEXT("late"));
        Acquired->SetNumberField(TEXT("slot"),1);Net.Handle(Acquired);
        TestTrue(TEXT("Move ack before metadata retains ownership"),Net.OwnsInventoryItem(TEXT("late")));
        Cache(TEXT("late"));Net.SyncInventoryItems();Order({TEXT("a"),TEXT("late"),TEXT("b"),TEXT("loot")});
        TestEqual(TEXT("Late metadata becomes usable inventory"),Mode->Characters.Active()->Items.Num(),4);
        Acquired->SetStringField(TEXT("id"),TEXT("failed"));Acquired->SetNumberField(TEXT("status"),54);Net.Handle(Acquired);
        TestFalse(TEXT("Failed transfer grants nothing"),Net.OwnsInventoryItem(TEXT("failed")));
        Net.Handle(Event(TEXT("remove"),TEXT("b")));Order({TEXT("a"),TEXT("late"),TEXT("loot")});
        Net.LootItems={TEXT("taken"),TEXT("remaining")};Net.PendingPickupSounds.Add(TEXT("taken"));Net.PendingPickupSounds.Add(TEXT("remaining"));
        auto Bulk=Event(TEXT("inventory_bulk"),TEXT("corpse"));Bulk->SetStringField(TEXT("owner"),Profile.Id);
        Bulk->SetBoolField(TEXT("transmute"),false);Bulk->SetNumberField(TEXT("status"),0);
        Bulk->SetArrayField(TEXT("items"),{MakeShared<FJsonValueString>(TEXT("taken"))});
        Bulk->SetArrayField(TEXT("remaining"),{MakeShared<FJsonValueString>(TEXT("remaining"))});
        Bulk->SetNumberField(TEXT("detail"),0x43d);Net.Handle(Bulk);Net.Handle(Bulk);
        TestTrue(TEXT("Partial receipt reports the secondary code"),Mode->Notice.Contains(TEXT("1085")));
        TestTrue(TEXT("Bulk reply keeps rejected items in corpse"),Net.LootItems==TArray<FString>{TEXT("remaining")});
        TestTrue(TEXT("Bulk reply settles pending transfers"),Net.PendingPickupSounds.IsEmpty());
        Bulk->SetBoolField(TEXT("transmute"),true);
        Bulk->SetArrayField(TEXT("remaining"),{MakeShared<FJsonValueString>(TEXT("glyph"))});
        Bulk->SetNumberField(TEXT("detail"),1105);
        Net.LootItems={TEXT("taken"),TEXT("glyph")};
        Net.Gold=37;Bulk->SetNumberField(TEXT("gold"),10);
        Net.Handle(Bulk);Net.Handle(Bulk);
        TestTrue(TEXT("Transmute removes only converted loot"),Net.LootItems==TArray<FString>{TEXT("glyph")});
        TestTrue(TEXT("Quest-item protection is explained"),Mode->Notice.Contains(TEXT("Quest"),ESearchCase::IgnoreCase));
        Bulk->SetArrayField(TEXT("items"),{});
        Bulk->SetNumberField(TEXT("status"),1105);Bulk->SetNumberField(TEXT("gold"),0);
        Net.Handle(Bulk);
        TestTrue(TEXT("A glyph-only receipt keeps the glyph available"),Net.LootItems==TArray<FString>{TEXT("glyph")});
        TestTrue(TEXT("Bulk receipts never double-credit the server balance"),Net.Gold==37);
        Order({TEXT("a"),TEXT("late"),TEXT("loot")});
        const int32 Count=Net.Objects.Num();
        for(int32 I=0;I<2100;++I){const FString Id=FString::FromInt(10000+I);
            Net.Handle(Event(TEXT("position"),Id));Net.Handle(Event(TEXT("visual"),Id));}
        TestEqual(TEXT("Orphan updates cannot exhaust object budget"),Net.Objects.Num(),Count);
        Net.Handle(Event(TEXT("object"),TEXT("new_enemy")));
        TestTrue(TEXT("A real create still succeeds after stale traffic"),Net.Objects.Contains(TEXT("new_enemy")));
        Net.Handle(Event(TEXT("remove"),TEXT("new_enemy")));Net.Handle(Event(TEXT("position"),TEXT("new_enemy")));
        TestFalse(TEXT("Deleted enemy is not resurrected by a late position"),Net.Objects.Contains(TEXT("new_enemy")));
        auto Respawn=Event(TEXT("object"),TEXT("new_enemy"));Respawn->SetNumberField(TEXT("instance"),2);Net.Handle(Respawn);
        auto Health=Event(TEXT("quality"),TEXT("new_enemy"));Health->SetNumberField(TEXT("table"),4);
        Health->SetNumberField(TEXT("key"),0x102);Health->SetNumberField(TEXT("value"),0);Net.Handle(Health);
        TestEqual(TEXT("Old death update cannot kill the replacement"),Net.Objects[TEXT("new_enemy")]->Health,-1.f);
        Health->SetNumberField(TEXT("instance"),2);Health->SetNumberField(TEXT("value"),50);Net.Handle(Health);
        TestEqual(TEXT("Current instance health is applied"),Net.Objects[TEXT("new_enemy")]->Health,50.f);
        Net.Handle(Event(TEXT("object"),Profile.Id));
        auto ModeEvent=Event(TEXT("mode"),Profile.Id);ModeEvent->SetNumberField(TEXT("mode"),0x41000010);Net.Handle(ModeEvent);
        TestTrue(TEXT("Native missile mode updates combat toggle"),Net.Combat);
        ModeEvent->SetNumberField(TEXT("mode"),AC2Motion::Peace);Net.Handle(ModeEvent);
        TestFalse(TEXT("Native peace mode updates combat toggle"),Net.Combat);
    }
    World->DestroyWorld(false);GEngine->DestroyWorldContext(World);return true;
}
#endif
