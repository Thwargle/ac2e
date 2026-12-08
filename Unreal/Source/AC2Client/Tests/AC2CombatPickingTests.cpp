#include "AC2Explorer.h"
#include "AC2GameMode.h"
#include "AC2GameUI.h"
#include "AC2Network.h"
#include "AC2WorldGrid.h"
#include "AC2WorldStream.h"
#include "Components/BoxComponent.h"
#include "Engine/Engine.h"
#include "Engine/GameInstance.h"
#include "Engine/World.h"
#include "GameFramework/WorldSettings.h"
#include "Misc/AutomationTest.h"
#include "ProceduralMeshComponent.h"
#include "SceneView.h"

#if WITH_DEV_AUTOMATION_TESTS
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FAC2CombatPickingTest,"AC2.Network.CombatBodyPicking",
    EAutomationTestFlags::EditorContext|EAutomationTestFlags::EngineFilter)
bool FAC2CombatPickingTest::RunTest(const FString&)
{
    const auto Init=UWorld::InitializationValues().AllowAudioPlayback(false).RequiresHitProxies(false)
        .CreateNavigation(false).CreateAISystem(false).ShouldSimulatePhysics(false).CreateFXSystem(false);
    auto* World=UWorld::CreateWorld(EWorldType::Game,false,NAME_None,nullptr,true,ERHIFeatureLevel::Num,&Init);
    GEngine->CreateNewWorldContext(EWorldType::Game).SetCurrentWorld(World);
    World->SetGameInstance(NewObject<UGameInstance>(GEngine));
    World->GetWorldSettings()->DefaultGameMode=AAC2GameMode::StaticClass();World->SetGameMode(FURL());
    World->InitializeActorsForPlay(FURL());
    auto* Mode=World->GetAuthGameMode<AAC2GameMode>();Mode->FrontEnd=false;
    Mode->DatDirectory=AC2::ResolveDatDirectory(TEXT(""));
    auto* PC=World->SpawnActor<AAC2PlayerController>();
    auto* Pawn=World->SpawnActor<AAC2Explorer>();PC->Possess(Pawn);
    Mode->Network=MakeUnique<FAC2Network>(Mode);
    auto& Net=*Mode->Network;
    Net.Phase=TEXT("world");Net.PlayerId=TEXT("100");Net.Cell=0x77b80001;Net.Combat=true;
    const FVector Camera=AC2::BlockOrigin(Net.Cell>>16)+FVector(8000,8000,200000);
    Pawn->SetActorLocation(Camera+FVector(100,0,0));
    Mode->Stream=MakeUnique<FAC2WorldStream>();Mode->Stream->Radius=0;
    FString Error;
    TestTrue(TEXT("Open active DAT for visibility"),Mode->Stream->Open(World,Mode->DatDirectory,Error));
    const double Deadline=FPlatformTime::Seconds()+20;
    while(!Mode->CellVisible(Net.Cell) && FPlatformTime::Seconds()<Deadline){Mode->Stream->Tick(Camera);FPlatformProcess::Sleep(.001f);}
    TestTrue(TEXT("Combat cell is visible"),Mode->CellVisible(Net.Cell));

    FSceneViewProjectionData View;
    View.ViewOrigin=Camera;
    View.ViewRotationMatrix=FMatrix(FPlane(0,0,1,0),FPlane(1,0,0,0),FPlane(0,1,0,0),FPlane(0,0,0,1));
    View.ProjectionMatrix=FReversedZPerspectiveMatrix(PI/4.,1.,1.,10.);
    View.SetViewRectangle(FIntRect(0,0,800,800));
    const FVector2D Center(400,400);
    const FString Front=TEXT("201"),Rear=TEXT("202");
    auto AddTarget=[&](const FString& Id,double Distance,bool Gap){
        auto Obj=MakeUnique<FAC2Network::FObject>();
        auto* Actor=World->SpawnActor<AActor>();
        auto* Mesh=NewObject<UProceduralMeshComponent>(Actor);
        Actor->AddInstanceComponent(Mesh);Actor->SetRootComponent(Mesh);
        Mesh->RegisterComponent();Actor->SetActorLocation(Camera+FVector(Distance,0,0));
        // Two narrow limbs enclose a gap at the center pixel. The rear target fills it.
        TArray<FVector> V={{0,-80,-70},{0,-40,-70},{0,-60,70},{0,40,-70},{0,80,-70},{0,60,70}};
        TArray<int32> Indices={0,1,2,3,4,5};
        if(!Gap){V={{0,-80,-70},{0,80,-70},{0,0,70}};Indices={0,1,2};}
        Mesh->CreateMeshSection(0,V,Indices,{}, {}, {}, {},false);
        Obj->Actor=Actor;Obj->Placed=true;Obj->Cell=Net.Cell;Net.Objects.Add(Id,MoveTemp(Obj));
        return Actor;
    };
    auto* NearActor=AddTarget(Front,400,true);
    TestEqual(TEXT("Click between limbs retains the projected body"),Net.WorldTargetAtPoint(Center,View,true),Front);
    TestTrue(TEXT("Outside the projected body misses"),Net.WorldTargetAtPoint(FVector2D(180,200),View,true).IsEmpty());
    auto& Body=*Net.Objects[Front];
    Body.Body=NearActor->GetRootComponent();
    Body.PresentationBounds=FBox(FVector(-450,-80,-70),FVector(0,80,70));
    TestEqual(TEXT("Melee bounds remain pickable when their back corners cross the camera"),Net.WorldTargetAtPoint(Center,View,true),Front);
    Body.PresentationBounds=FBox(ForceInit);
    auto* FarActor=AddTarget(Rear,600,false);
    TestEqual(TEXT("A rear body visible through the gap beats a nearer bounds hit"),Net.WorldTargetAtPoint(Center,View,true),Rear);
    FVector2D Limb;
    FSceneView::ProjectWorldToScreen(Camera+FVector(400,60,0),View.GetConstrainedViewRect(),View.ComputeViewProjectionMatrix(),Limb);
    TestEqual(TEXT("The nearer visible limb wins"),Net.WorldTargetAtPoint(Limb,View,true),Front);
    auto* WallActor=World->SpawnActor<AActor>();
    auto* Wall=NewObject<UBoxComponent>(WallActor);WallActor->SetRootComponent(Wall);
    Wall->SetBoxExtent(FVector(10,200,200));Wall->SetCollisionProfileName(TEXT("BlockAll"));
    Wall->RegisterComponent();WallActor->SetActorLocation(Camera+FVector(200,0,0));
    TestTrue(TEXT("Scenery occludes both exact and fallback hits"),Net.WorldTargetAtPoint(Center,View,true).IsEmpty());
    WallActor->SetActorEnableCollision(false);
    {
        const auto UI=SNew(SAC2GameUI).Mode(Mode);UI->Size=FVector2D(1600,900);UI->Mouse=FVector2D(800,150);
        SAC2GameUI::FWorldPick Press;Press.HasRay=true;Press.ObjectId=Net.WorldTargetAtPoint(Center,View,true);
        FarActor->AddActorWorldOffset(FVector(0,200,0));
        TestEqual(TEXT("During the click the pointer now hits the other enemy"),Net.WorldTargetAtPoint(Center,View,true),Front);
        TestTrue(TEXT("Right release handles the original body"),UI->WorldClick(EKeys::RightMouseButton,false,&Press));
        TestEqual(TEXT("Original creature is selected"),Net.TargetId,Rear);
        TestEqual(TEXT("Original creature is examined in combat"),Net.ExaminationId,Rear);
        TestTrue(TEXT("Inspection preserves combat mode"),Net.Combat);
        UI->WorldNameRects.Add(Front,FSlateRect(780,130,820,170));
        TestTrue(TEXT("Right-clicking the other creature's name succeeds"),UI->WorldClick(EKeys::RightMouseButton,false));
        TestEqual(TEXT("Name and body use the same ID path"),Net.ExaminationId,Front);
        FarActor->SetActorHiddenInGame(true);
        UI->WorldClick(EKeys::RightMouseButton,false,&Press);
        TestEqual(TEXT("A vanished pressed enemy cannot replace the examination"),Net.ExaminationId,Front);
    }
    NearActor->Destroy();FarActor->Destroy();WallActor->Destroy();
    PC->UnPossess();Mode->Stream.Reset();Mode->Network.Reset();
    World->DestroyWorld(false);GEngine->DestroyWorldContext(World);
    return true;
}
#endif
