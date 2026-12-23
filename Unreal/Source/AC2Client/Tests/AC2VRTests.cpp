#if WITH_DEV_AUTOMATION_TESTS
#include "AC2VR.h"
#include "AC2GameMode.h"
#include "AC2SkillData.h"
#include "Misc/AutomationTest.h"
#include "Misc/ConfigCacheIni.h"
#include "Misc/Paths.h"
#include "Misc/FileHelper.h"

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FAC2VRInputTest,"AC2.VR.Input",
    EAutomationTestFlags::EditorContext|EAutomationTestFlags::EngineFilter)
bool FAC2VRInputTest::RunTest(const FString&)
{
    using namespace AC2VR;
    FButtonState Pull;
    TestFalse(TEXT("Noise"),Pull.Update(true,.32f));
    TestTrue(TEXT("Axis engages"),Pull.Update(true,.72f));
    TestFalse(TEXT("Digital echo"),Pull.Update(false,1));
    TestFalse(TEXT("Hysteresis"),Pull.Update(true,.39f));
    TestFalse(TEXT("Digital release while held"),Pull.Update(false,0));
    TestTrue(TEXT("One release"),Pull.Update(true,.2f) && !Pull.Down);
    TestTrue(TEXT("Stick dead zone"),Stick({.11,.12}).IsZero());
    TestTrue(TEXT("Diagonal capped"),FMath::IsNearlyEqual(Stick({1,1}).Size(),1.));
    FTurn Turn;
    TestEqual(TEXT("First snap"),Turn.Step(1,.01,false),30.);
    TestEqual(TEXT("No repeat at full tilt"),Turn.Step(-1,.02,false),0.);
    Turn.Step(0,.01,false);
    TestEqual(TEXT("Opposite snap after reset"),Turn.Step(-1,.01,false),-30.);
    TestEqual(TEXT("Smooth turn is time based"),Turn.Step(1,.05,true),4.);
    return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FAC2VRLayoutTest,"AC2.VR.Surface",
    EAutomationTestFlags::EditorContext|EAutomationTestFlags::EngineFilter)
bool FAC2VRLayoutTest::RunTest(const FString&)
{
    using namespace AC2VR;
    const FVector Origin(55,-27,168);
    const FRotator Yaw(0,64,0);
    const FTransform Panel(Yaw,Origin+Yaw.Vector()*118);
    FSettings Settings;
    FVector2D P;
    for(int Size=0;Size<=3;++Size)
    {
        Settings.Size=Size;
        const auto D=Settings.Dimensions();
        TestTrue(TEXT("Tracked center"),Project(Panel,D,Origin,Yaw.Vector(),P) && P.Equals({640,480},.001));
        const FVector Hand=Origin+FVector(9,-22,-42);
        const auto Ray=(Panel.TransformPosition(FVector(0,-D.X*.25,D.Y*.25))-Hand).GetSafeNormal();
        TestTrue(TEXT("Offset hand"),Project(Panel,D,Hand,Ray,P) && P.Equals({320,240},.001));
        TestFalse(TEXT("Behind ray"),Project(Panel,D,Hand,-Ray,P));
        TestFalse(TEXT("Out of bounds"),Project(Panel,D,Origin,Yaw.RotateVector({1,2,0}),P));
    }
    return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FAC2VRSettingsTest,"AC2.VR.Bindings",
    EAutomationTestFlags::EditorContext|EAutomationTestFlags::EngineFilter)
bool FAC2VRSettingsTest::RunTest(const FString&)
{
    using namespace AC2VR;
    const FString Ini=FPaths::ConvertRelativePathToFull(FPaths::CreateTempFilename(*FPaths::ProjectSavedDir(),TEXT("VRSettings"),TEXT(".ini")));
    FFileHelper::SaveStringToFile(TEXT("[SectionsToSave]\nbCanSaveAllSections=true\n"),*Ini);
    GConfig->LoadFile(Ini);
    FSettings First;
    for(int I=0;I<Count;++I)
    {
        const auto Original=First.Actions[I];
        TestTrue(TEXT("Default action exists"),Commands().ContainsByPredicate([&](const auto& C){return C.Id==Original;}));
        First.Cycle(I,1);
        TestTrue(TEXT("Reserved menu cannot be unbound"), (First.Actions[I]==Original)==(I==Menu));
        First.Cycle(I,-1);
        TestEqual(TEXT("Reverse binding"),First.Actions[I],Original);
    }
    First.Actions[X]="Slot10";First.Actions[Y]=NAME_None;
    First.Head=false;First.Smooth=true;First.Swap=true;First.Size=9;First.Speed=-4;
    First.Actions[RightTrigger]="Weapon";First.Actions[B]="SpellPrev";
    First.Motion=false;First.DrawLength=40;
    First.Save(Ini);
    GConfig->UnloadFile(Ini);
    GConfig->LoadFile(Ini);
    FSettings Next;
    Next.Load(Ini);
    TestTrue(TEXT("Comfort options survive reload"),!Next.Head && Next.Smooth && Next.Swap);
    TestTrue(TEXT("Bounds"),Next.Size==3 && Next.Speed==1);
    TestTrue(TEXT("Gesture bindings and calibration survive reload"),Next.Actions[RightTrigger]=="Weapon" &&
        Next.Actions[B]=="SpellPrev" && !Next.Motion && Next.DrawLength==40);
    TestEqual(TEXT("Rebound X"),Next.Actions[X],FName("Slot10"));
    TestTrue(TEXT("Unbound Y"),Next.Actions[Y].IsNone());
    GConfig->UnloadFile(Ini);
    IFileManager::Get().Delete(*Ini);
    return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FAC2VRGestureTest,"AC2.VR.Physical.Gestures",
    EAutomationTestFlags::EditorContext|EAutomationTestFlags::EngineFilter)
bool FAC2VRGestureTest::RunTest(const FString&)
{
    using namespace AC2VR;
    for(int Hz:{60,72,90,120})
    {
        FStroke Stroke;
        auto Sample=[&](double Y,double Dt)
        {return Stroke.Advance({30,Y,-20},{105,Y,-20},Dt);};
        const double Dt=1./Hz;
        for(int I=0;I<Hz;++I)TestFalse(TEXT("Jitter"),Sample(I%2?1:0,Dt));
        TestFalse(TEXT("Tracking jump"),Sample(180,Dt));
        TestFalse(TEXT("Hitch"),Sample(0,.17));
        for(int I=0;I<Hz;++I)TestFalse(TEXT("Slow extension"),Sample(70.*I/Hz,Dt));
        int Count=0;
        for(int J=0;J<2;++J)
        {
            for(int I=0;I<Hz/2;++I)
                if(Sample(70+240.*I/Hz,Dt)){++Count;Stroke.Contact();}
            for(int I=0;I<Hz/4;++I)Sample(70+240.*(Hz/2-1)/Hz,Dt);
            for(int I=0;I<Hz/4;++I)Sample(70,Dt);
        }
        TestEqual(TEXT("Two deliberate swings, one contact each"),Count,2);
        FDraw Pull;
        const FVector Bow(60,0,0);
        TestFalse(TEXT("Unreachable nock"),Pull.Begin(1,FVector::ZeroVector,Bow));
        TestTrue(TEXT("Nock"),Pull.Begin(0,Bow,Bow));
        TestFalse(TEXT("Other key cannot take over"),Pull.Begin(1,Bow,Bow));
        TestFalse(TEXT("Tap"),Pull.Ready(60));
        for(int I=1;I<=Hz/2;++I)Pull.Update(Bow-FVector(120.*I/Hz,0,0),Bow,Dt);
        TestTrue(TEXT("Full pull"),Pull.Ready(60) && FMath::IsNearlyEqual(Pull.Power(60),1.));
        TestTrue(TEXT("Calibrated draw"),Pull.Power(80)<1. && Pull.Ready(80));
        TestFalse(TEXT("Lost tracking cancels"),Pull.Update({0,0,100},Bow,Dt));
        TestFalse(TEXT("Interrupted draw never fires"),Pull.Ready(60));
    }
    return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FAC2VRImplementTest,"AC2.VR.Physical.DATWeapons",
    EAutomationTestFlags::EditorContext|EAutomationTestFlags::EngineFilter)
bool FAC2VRImplementTest::RunTest(const FString&)
{
    using namespace AC2VR;
    const FString Dir=AC2::ResolveDatDirectory(TEXT(""));
    FString Error;
    FAC2CharacterCatalog Catalog;
    if(!TestTrue(TEXT("Open selected DAT"),Catalog.Open(Dir,Error)))return false;
    const bool Ice=Catalog.Items.Contains(0x47000516);
    // Entity exemplars read through the same property loader used by worn items.
    const uint32 IceIds[]={0x060d,0x0515,0x051b,0x0521,0x06fd,0x0745,0x0776,0x1fc1,0x0516,0x071f,0x06fb,
        0x0726,0x071c,0x0727,0x0728,0x0522,0x071e,0x0721,0x0517,0x0880,0x0528,0x0526};
    const uint32 LegIds[]={0x10cd,0x07ee,0x07ed,0x07f7,0x0fef,0x0ee6,0x0f25,0x1cc8,0x0807,0x0f3b,0x0fe5,
        0x10c7,0x0eeb,0x10d9,0x10ca,0x07f6,0x0f28,0x10c2,0x07e0,0x0fec,0x378c,0x13cf};
    for(int I=0;I<22;++I)
    {
        const uint32 Id=0x47000000 | (Ice?IceIds[I]:LegIds[I]);
        Catalog.LoadNetworkItem(Dir,Id);
        const auto* Item=Catalog.Items.Find(Id);
        const uint32 Implement=Item?Item->Implement.Get(0):0;
        const FString Label=FString::Printf(TEXT("%08x %s"),Id,*FAC2SkillData::ImplementName(1u<<I));
        TestEqual(*Label,Implement,1u<<I);
        TestTrue(*Label,Weapon(Implement,0).Kind!=EWeapon::None);
    }
    TestTrue(TEXT("Bow requires two hands"),Weapon(4,0x41000010).Kind==EWeapon::Bow);
    TestTrue(TEXT("Chuck changes stance"),Weapon(0x100,0x41000015).Kind==EWeapon::Missile && Weapon(0x100,0x4100000a).Kind==EWeapon::Melee);
    TestTrue(TEXT("Gunblade"),Weapon(0x80,0x41000010).Kind==EWeapon::Missile && Weapon(0x80,0x4100000a).Kind==EWeapon::Melee);
    TestTrue(TEXT("Caster stance"),Weapon(0x200000,0x41000011).Kind==EWeapon::Caster && Weapon(0x200000,0x41000010).Kind==EWeapon::Missile);
    TestTrue(TEXT("Shield never strikes"),Weapon(0x10,0x4100000a).Kind==EWeapon::Shield);
    TestTrue(TEXT("Unarmed"),Weapon(1,0).Kind==EWeapon::Melee && Weapon(0x80000000,0).Kind==EWeapon::Melee);
    TestTrue(TEXT("Reject skill masks and missing data"),Weapon(0x3fffee,0).Kind==EWeapon::None && Weapon(0,0).Kind==EWeapon::None);
    return true;
}
#endif
