#include "AC2RadarData.h"
#include "AC2MapUI.h"
#include "AC2GameMode.h"
#include "Engine/Engine.h"
#include "Engine/GameInstance.h"
#include "Engine/World.h"
#include "GameFramework/WorldSettings.h"
#include "Misc/AutomationTest.h"
#if WITH_EDITOR
#include "Engine/TextureRenderTarget2D.h"
#include "ImageUtils.h"
#include "RenderingThread.h"
#include "Slate/WidgetRenderer.h"
#endif

#if WITH_DEV_AUTOMATION_TESTS
#if WITH_EDITOR
// Exercise the real DAT compass and Slate draw path without a game connection.
class SAC2RadarFixture : public SLeafWidget
{
public:
    SLATE_BEGIN_ARGS(SAC2RadarFixture) {} SLATE_END_ARGS()
    void Construct(const FArguments&) {}
    FAC2MapUI Map;
    mutable FAC2Fonts Fonts;
    FVector2D ComputeDesiredSize(float) const override {return FVector2D(160,160);}
    int32 OnPaint(const FPaintArgs&,const FGeometry& G,const FSlateRect&,FSlateWindowElementList& Out,
                  int32 Layer,const FWidgetStyle&,bool) const override
    {
        return Map.Paint(Out,Layer,G,Fonts);
    }
};
#endif
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FAC2RadarDataTest,"AC2.Data.RetailRadar",
    EAutomationTestFlags::EditorContext|EAutomationTestFlags::EngineFilter)
bool FAC2RadarDataTest::RunTest(const FString&)
{
    FAC2RadarData Data;FString Error;
    if(!TestTrue(TEXT("Installed native radar metadata loads"),Data.Open(AC2::ResolveDatDirectory(TEXT("")),Error)))
    {AddError(Error);return false;}
    // EntityDesc -> script class -> inherited template, including indirect bases.
    // The two DAT revisions remap EntityDesc DIDs. Identify the installed
    // AdminAvatar record before checking the corresponding native entities.
    const bool Later=Data.Look(0x47000531).Category==AC2Radar::Players;
    TestTrue(TEXT("Recognized installed AdminAvatar fixture"),Later || Data.Look(0x4700110e).Category==AC2Radar::Players);
    // Optional full archive dump for independent comparison with WLib dispatch.
    if(FParse::Param(FCommandLine::Get(),TEXT("AC2RadarAudit"))){
        FAC2DatArchive Portal;TArray<FAC2DatEntry> Entries;
        if(!Portal.Open(AC2::ResolveDatDirectory(TEXT(""))/TEXT("portal.dat"),1,Error) ||
           !Portal.Enumerate(Entries,Error)){AddError(Error);return false;}
        FString Rows=TEXT("entity\tcategory\tshape\targb\tselectable\tlevel\tgroup\n");
        for(const auto& E:Entries)if(E.Id>>24==0x47){
            const auto L=AC2Radar::Resolve(Data.Look(E.Id),1,{},{},{});
            Rows+=FString::Printf(TEXT("%08X\t%u\t%08X\t%08X\t%d\t%d\t%d\n"),E.Id,L.Category,
                L.Shape,L.Color.ToFColorSRGB().ToPackedARGB(),L.Selectable,L.Level,L.Group);
        }
        const FString Output=FPaths::ProjectSavedDir()/(Later?TEXT("Radar-Icefire.tsv"):TEXT("Radar-Legions.tsv"));
        TestTrue(TEXT("Saved full radar audit"),FFileHelper::SaveStringToFile(Rows,*Output,FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM));
    }
    const uint32 LegacyEntities[]={0x4700053f,0x470012f9,0x4700110e,0x4700079a,0x47000714,0x4700079b,0x470008a2};
    const uint32 LaterEntities[]={0x47000676,0x470031fb,0x47000531,0x47001bff,0x47001143,0x47000fce,0x47000ead};
    const uint32* Entities=Later?LaterEntities:LegacyEntities;
    const uint32 Categories[]={1,2,4,8,16,32,32};
    for(int32 I=0;I<UE_ARRAY_COUNT(Categories);++I){
        const auto L=Data.Look(Entities[I]);
        TestEqual(*FString::Printf(TEXT("Native category %08X"),Entities[I]),L.Category,Categories[I]);
        TestFalse(TEXT("Unrelated category cannot display or receive a radar hit"),L.Visible(63&~Categories[I]));
    }
    const auto Override=Data.Look(Later?0x47000676:0x4700289e);
    TestEqual(TEXT("DAT custom shape wins over monster default"),Override.Shape,0x40000002u);
    TestTrue(TEXT("DAT custom ARGB color is preserved"),Override.Color.Equals(FLinearColor(0,1,0,1)));
    TestFalse(TEXT("Authored no-blip objects stay hidden with every category enabled"),Data.Look(Later?0x47000892:0x47001d35).Visible(63));
    TestFalse(TEXT("Unknown entity does not masquerade as a monster"),Data.Look(0x47ffffff).Visible(63));
    TestFalse(TEXT("Unknown native class stays hidden"),Data.Look(0xffff).Visible(63));
    TestTrue(TEXT("NPC has native yellow edges"),AC2Radar::DefaultLook(AC2Radar::NPCs).Color.Equals(FLinearColor(1,1,0)));
    const auto Monster=AC2Radar::DefaultLook(AC2Radar::Monsters);
    const auto Corpse=AC2Radar::Resolve(Monster,0,{}, {}, {});
    TestTrue(TEXT("Corpse label switches to the native item color"),Corpse.Color.Equals(AC2Radar::DefaultLook(AC2Radar::Items).Color));
    const auto Live=AC2Radar::Resolve(Monster,1,{}, {}, {});
    TestEqual(TEXT("Equal level is orange"),Live.Color.ToFColorSRGB(),FColor(255,163,0));
    const auto Colored=AC2Radar::Resolve(Monster,0,{}, {}, 0x8040a0ffu);
    TestEqual(TEXT("Server ARGB survives Slate gamma and retains alpha"),Colored.Color.ToFColorSRGB(),FColor(64,160,255,128));
    using namespace AC2Radar;
    const auto Tint=[](FLook Look,const FContext& Context){
        return Resolve(Look,1,{},{},{},Context).Color.ToFColorSRGB();
    };
    FContext View;
    const auto Group=Data.Look(Later?0x47000677:0x470007a1);
    TestTrue(TEXT("Group and level read from installed EntityDesc"),Group.Group && Group.Level==(Later?38:7));
    if(!Later){
        TestEqual(TEXT("Legacy numeric AI table preserves monster level"),Data.Look(0x470012b1).Level,56);
        TestTrue(TEXT("Legacy numeric AI table preserves group flag"),Data.Look(0x47001829).Group);
    }
    TestEqual(TEXT("Higher group monster"),Tint(Group,View),FColor(191,0,0));
    View.ViewerLevel=Group.Level;
    TestEqual(TEXT("Equal group monster"),Tint(Group,View),FColor(191,99,0));
    View.Group=false;
    TestEqual(TEXT("Live group flag overrides template"),Tint(Group,View),FColor(255,163,0));
    View.Level=Group.Level+1;
    TestEqual(TEXT("Live level overrides template"),Tint(Group,View),FColor::Red);
    TestEqual(TEXT("Explicit DAT color survives level changes"),Tint(Override,View),FColor::Green);
    TestEqual(TEXT("White monster stays white"),Tint(Data.Look(Later?0x47001b5e:0x4700143c),View),FColor::White);
    TestEqual(TEXT("NPC branch outside NPCTemplate"),Data.Look(Later?0x47002de8:0x470007dd).Category,uint32(NPCs));
    TestEqual(TEXT("Alternate monster family"),Data.Look(Later?0x47001b4a:0x4700202e).Category,uint32(Monsters));
    TestEqual(TEXT("Portal edges override"),Data.Look(Later?0x47001174:0x47003696).Shape,0x40000007u);
    TestEqual(TEXT("Portal display bytes"),Tint(Data.Look(Entities[3]),View),FColor(191,68,255));
    const auto Stone=Data.Look(Later?0x470011bd:0x47001daa);
    TestEqual(TEXT("Item subclass with L marker"),Stone.Category,uint32(Lifestones));
    TestEqual(TEXT("Lifestone display bytes"),Tint(Stone,View),FColor(0,102,255));
    View.Summoned=true;
    TestEqual(TEXT("Other neutral summon"),Tint(Monster,View),FColor(178,178,0));
    const auto Private=Data.Look(Later?0x4700082e:0x47001c74);
    TestFalse(TEXT("Another player's private marker is hidden"),Resolve(Private,1,{},{},{},View).Visible(63));
    View.OwnSummon=true;
    TestEqual(TEXT("Own private marker"),Tint(Private,View),FColor(0,0,191));
    TestEqual(TEXT("Own normal summon"),Tint(Monster,View),FColor::Yellow);
    View={};
    const auto Player=Data.Look(Entities[2]);
    TestEqual(TEXT("Unrelated player"),Tint(Player,View),FColor::White);
    View.SameFaction=true;
    TestEqual(TEXT("Same kingdom"),Tint(Player,View),FColor(239,119,155));
    View.Hostile=true;
    TestEqual(TEXT("Hostile player"),Tint(Player,View),FColor::Red);
    View.SameMonarch=true;
    TestEqual(TEXT("Common monarch precedes PK"),Tint(Player,View),FColor(0,255,198));
    View.Fellow=true;
    TestEqual(TEXT("Fellowship precedes allegiance"),Tint(Player,View),FColor::Green);
    View.LootClaim=true;
    TestEqual(TEXT("Claimed corpse"),Tint(Data.Look(Later?0x47000539:0x47001109),View),FColor(255,102,255));
    FAC2MapUI Map;
    Map.RadarRect=FIntRect(0,0,143,143);
    Map.Contacts.Add({FVector2D(50,50),TEXT("first"),TEXT("First"),{},false,Monster});
    Map.Contacts.Add({FVector2D(54,50),TEXT("second"),TEXT("Second"),{},false,Player});
    TestTrue(TEXT("First contact wins overlap even at four pixels"),Map.RadarHit({54,50})==&Map.Contacts[0]);
    TestTrue(TEXT("Squared distance 17 misses"),Map.RadarHit({54,51})==&Map.Contacts[1]);
    Map.SetRadarOptions(Players,true);
    TestTrue(TEXT("Masked contact does not intercept a click"),Map.RadarHit({54,50})==&Map.Contacts[1]);
    TestNull(TEXT("Five pixels is outside selection"),Map.RadarHit({59,50}));
    TestEqual(TEXT("Monster X has five pixels"),AC2Radar::Pixels(0x40000004).Num(),5);
    TestEqual(TEXT("NPC edges have four pixels"),AC2Radar::Pixels(0x40000007).Num(),4);
    TestEqual(TEXT("Portal hollow square has eight pixels"),AC2Radar::Pixels(0x40000005).Num(),8);
    TestEqual(TEXT("Lifestone L has four pixels"),AC2Radar::Pixels(0x40000006).Num(),4);
    TestEqual(TEXT("Selected marker adds twenty outline pixels"),AC2Radar::Pixels(0x40000004,true).Num(),25);
    TestTrue(TEXT("No-blip has no selection outline"),AC2Radar::Pixels(0x4000000b,true).IsEmpty());
    // Rows from DrawPoint through DrawFace, top to bottom, left to right.
    const uint16 Patterns[]={0b000010000,0b111111111,0b010111010,0b101010101,0b111101111,
        0b100100110,0b010101010,0b101000101,0b111010010,0b101000111};
    for(uint32 S=0x40000001;S<=0x4000000a;++S){
        const auto Pixels=AC2Radar::Pixels(S);TSet<FIntPoint> Unique;
        for(const auto& P:Pixels){Unique.Add(P);TestTrue(TEXT("Native symbol fits three pixels"),FMath::Abs(P.X)<=1&&FMath::Abs(P.Y)<=1);}
        TestEqual(TEXT("Pixel positions never repeat"),Unique.Num(),Pixels.Num());
        uint16 Pattern=0;
        for(const auto& P:Pixels)Pattern|=1u<<(8-((P.Y+1)*3+P.X+1));
        TestEqual(TEXT("Exact retail glyph"),Pattern,Patterns[S-0x40000001]);
        const auto Selected=AC2Radar::Pixels(S,true);
        for(int32 Y=-3;Y<=3;++Y)for(int32 X=-3;X<=3;++X){
            const bool Outline=(FMath::Abs(X)==3 && FMath::Abs(Y)<3)||(FMath::Abs(Y)==3 && FMath::Abs(X)<3);
            TestEqual(TEXT("Same glyph with open-corner selection outline"),
                Selected.Contains(FIntPoint(X,Y)),Outline || Unique.Contains(FIntPoint(X,Y)));
        }
    }
#if WITH_EDITOR
    if(FParse::Param(FCommandLine::Get(),TEXT("AC2RadarRender"))){
        const auto Widget=SNew(SAC2RadarFixture);
        auto& Radar=Widget->Map;
        const auto Directory=AC2::ResolveDatDirectory(TEXT(""));
        auto Assets=MakeUnique<FAC2AssetLibrary>();
        if(!Radar.Open(Directory,Error) || !Assets->Open(Directory,Error) || !Widget->Fonts.Open(Directory,Error)){
            AddError(Error);return false;
        }
        const auto Init=UWorld::InitializationValues().AllowAudioPlayback(false).RequiresHitProxies(false)
            .CreateNavigation(false).CreateAISystem(false).ShouldSimulatePhysics(false).CreateFXSystem(false);
        auto* World=UWorld::CreateWorld(EWorldType::Game,false,NAME_None,nullptr,true,ERHIFeatureLevel::Num,&Init);
        GEngine->CreateNewWorldContext(EWorldType::Game).SetCurrentWorld(World);
        World->SetGameInstance(NewObject<UGameInstance>(GEngine));
        World->GetWorldSettings()->DefaultGameMode=AAC2GameMode::StaticClass();
        World->SetGameMode(FURL());World->InitializeActorsForPlay(FURL());
        auto* Mode=World->GetAuthGameMode<AAC2GameMode>();Mode->DatDirectory=Directory;
        Radar.SetRadarOptions(63,false);
        Radar.Update(*Mode,{160,160},*Assets,Widget->Fonts);
        const FVector2D Center=FVector2D(Radar.RadarRect.Min)+Radar.RadarCenter;
        const auto Place=[&](int X,int Y,FLook Look,bool Selected=false){
            Radar.Contacts.Add({Center+FVector2D(X,Y),{},{},{},Selected,Look});
        };
        Place(-28,-22,Monster);Place(-9,-22,Live,true);
        Place(9,-22,Resolve(Group,1,{},{},{}));
        FContext Equal;Equal.ViewerLevel=Group.Level;
        Place(28,-22,Resolve(Group,1,{},{},{},Equal));
        Place(-28,0,DefaultLook(NPCs));Place(-10,0,DefaultLook(Portals));Place(10,0,Stone);Place(28,0,Corpse);
        Place(-28,22,Player);
        FContext Social;Social.Fellow=true;
        Place(-9,22,Resolve(Player,1,{},{},{},Social));
        Social.Fellow=false;Social.SameMonarch=true;
        Place(9,22,Resolve(Player,1,{},{},{},Social));
        Social.SameMonarch=false;Social.SameFaction=true;
        Place(28,22,Resolve(Player,1,{},{},{},Social));
        Widget->SlatePrepass();FWidgetRenderer Renderer(true);
        TStrongObjectPtr<UTextureRenderTarget2D> Target(NewObject<UTextureRenderTarget2D>());
        Target->ClearColor=FLinearColor::Black;Target->InitCustomFormat(160,160,PF_B8G8R8A8,true);
        Target->UpdateResourceImmediate(true);
        Renderer.DrawWidget(Target.Get(),Widget,FVector2D(160,160),0.f);FlushRenderingCommands();
        FReadSurfaceDataFlags Flags;Flags.SetLinearToGamma(false);TArray<FColor> Rendered;
        if(TestTrue(TEXT("Read radar pixels"),Target->GameThread_GetRenderTargetResource()->ReadPixels(Rendered,Flags))){
            for(const auto& C:Radar.Contacts){
                const auto Expected=C.Look.Color.ToFColorSRGB();
                for(const auto& P:Pixels(C.Look.Shape,C.Selected)){
                    const int X=int(C.Point.X)+P.X,Y=int(C.Point.Y)+P.Y;
                    if(!TestTrue(TEXT("Contact inside rendered target"),X>=0 && X<160 && Y>=0 && Y<160))continue;
                    const auto& Actual=Rendered[160*Y+X];
                    TestTrue(FString::Printf(TEXT("Radar (%d,%d) expected %s rendered %s"),X,Y,*Expected.ToString(),*Actual.ToString()),
                        FMath::Abs(Actual.R-Expected.R)<=2 && FMath::Abs(Actual.G-Expected.G)<=2 && FMath::Abs(Actual.B-Expected.B)<=2);
                }
            }
            for(auto& P:Rendered)P.A=255;
            TArray64<uint8> PNG;FImageUtils::PNGCompressImageArray(160,160,Rendered,PNG);
            const FString Output=FPaths::ScreenShotDir()/(Later?TEXT("Radar-Icefire.png"):TEXT("Radar-Legions.png"));
            IFileManager::Get().MakeDirectory(*FPaths::ScreenShotDir(),true);
            TestTrue(TEXT("Saved rendered radar"),FFileHelper::SaveArrayToFile(PNG,*Output));
        }
        World->DestroyWorld(false);GEngine->DestroyWorldContext(World);
    }
#endif
    TArray<uint8> Truncated={5,0,0,0x56};
    TestFalse(TEXT("Truncated script metadata fails closed"),Data.DecodeClasses(Truncated));
    return true;
}
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FAC2RadarUpdatesTest,"AC2.Data.RadarQualityUpdates",
    EAutomationTestFlags::EditorContext|EAutomationTestFlags::EngineFilter)
bool FAC2RadarUpdatesTest::RunTest(const FString&)
{
    const auto Init=UWorld::InitializationValues().AllowAudioPlayback(false).RequiresHitProxies(false)
        .CreateNavigation(false).CreateAISystem(false).ShouldSimulatePhysics(false).CreateFXSystem(false);
    auto* World=UWorld::CreateWorld(EWorldType::Game,false,NAME_None,nullptr,true,ERHIFeatureLevel::Num,&Init);
    GEngine->CreateNewWorldContext(EWorldType::Game).SetCurrentWorld(World);
    World->SetGameInstance(NewObject<UGameInstance>(GEngine));World->GetWorldSettings()->DefaultGameMode=AAC2GameMode::StaticClass();
    World->SetGameMode(FURL());World->InitializeActorsForPlay(FURL());
    {
        FAC2Network Net(World->GetAuthGameMode<AAC2GameMode>());
        Net.Objects.Add(TEXT("202"),MakeUnique<FAC2Network::FObject>());
        auto& Obj=*Net.Objects[TEXT("202")];Obj.Instance=8;
        auto Event=[&](uint32 Table,uint32 Key,int64 Value,int32 Instance=8){
            auto J=MakeShared<FJsonObject>();J->SetStringField(TEXT("event"),TEXT("quality"));J->SetStringField(TEXT("id"),TEXT("202"));
            J->SetNumberField(TEXT("table"),Table);J->SetNumberField(TEXT("key"),Key);J->SetNumberField(TEXT("instance"),Instance);
            if(Table==12)J->SetStringField(TEXT("value"),FString::Printf(TEXT("%lld"),Value));else J->SetNumberField(TEXT("value"),Value);
            Net.Handle(J);
        };
        Event(4,0x268,0x4000000b);
        TestTrue(TEXT("No-blip visual quality is retained"),Obj.RadarShape.IsSet() && *Obj.RadarShape==0x4000000b);
        Event(4,0x268,0x40000002,7);
        TestEqual(TEXT("Stale instance cannot restore a hidden marker"),*Obj.RadarShape,0x4000000bu);
        Event(4,0x268,0);
        TestTrue(TEXT("Explicit invalid shape is distinct from no override"),Obj.RadarShape.IsSet() && *Obj.RadarShape==0);
        Event(1,0x270,0);TestTrue(TEXT("Live nonselectability hides radar contact"),Obj.RadarSelectable.IsSet() && !*Obj.RadarSelectable);
        Event(1,0x270,1);TestTrue(TEXT("Live selectability can be restored"),*Obj.RadarSelectable);
        Event(12,0x259,0xff00ff00);TestTrue(TEXT("Long-int color is accepted from decimal bridge string"),Obj.RadarColor.IsSet() && *Obj.RadarColor==0xff00ff00);
        Event(12,0x259,0xffffffff,6);TestEqual(TEXT("Stale color is ignored"),*Obj.RadarColor,0xff00ff00u);
        Event(4,0x12e,12);Event(1,9515,1);
        Event(4,0x12e,45,7);Event(1,9515,0,7);
        TestTrue(TEXT("Stale level and group changes ignored"),Obj.RadarLevel.Get(0)==12 && Obj.RadarGroup.Get(false));
        TestEqual(TEXT("Radar updates do not change gameplay health"),Obj.Health,-1.f);
    }
    World->DestroyWorld(false);GEngine->DestroyWorldContext(World);return true;
}
#endif
