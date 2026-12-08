#include "AC2NativeMaterial.h"
#include "AC2WorldStream.h"
#include "AC2WorldGrid.h"
#include "Components/PointLightComponent.h"
#include "Components/SceneCaptureComponent2D.h"
#include "Engine/TextureRenderTarget2D.h"
#include "RHI.h"
#include "Engine/Engine.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "GameFramework/PlayerController.h"
#include "Misc/AutomationTest.h"
#include "Tests/AutomationCommon.h"

#if WITH_DEV_AUTOMATION_TESTS
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FAC2DungeonShadowTest,"AC2.Data.DungeonShadowStability",
    EAutomationTestFlags::EditorContext|EAutomationTestFlags::EngineFilter)
bool FAC2DungeonShadowTest::RunTest(const FString&)
{
    const auto Init=UWorld::InitializationValues().AllowAudioPlayback(false).RequiresHitProxies(false)
        .CreateNavigation(false).CreateAISystem(false).ShouldSimulatePhysics(false).CreateFXSystem(false);
    auto* World=UWorld::CreateWorld(EWorldType::Game,false,NAME_None,nullptr,true,ERHIFeatureLevel::Num,&Init);
    GEngine->CreateNewWorldContext(EWorldType::Game).SetCurrentWorld(World);
    World->InitializeActorsForPlay(FURL());
    auto* PC=World->SpawnActor<APlayerController>();auto* Camera=World->SpawnActor<AActor>();
    Camera->SetRootComponent(NewObject<USceneComponent>(Camera));Camera->GetRootComponent()->RegisterComponent();
    PC->SetViewTarget(Camera);
    auto Stream=MakeShared<FAC2WorldStream>();FString Error;
    if(!TestTrue(TEXT("Open native dungeon"),Stream->Open(World,AC2::ResolveDatDirectory(TEXT("")),Error))) {
        World->DestroyWorld(false);GEngine->DestroyWorldContext(World);return false;
    }
    Stream->SetInteriorCell(0x03fd0130);
    const double Started=FPlatformTime::Seconds();
    ADD_LATENT_AUTOMATION_COMMAND(FFunctionLatentCommand([this,World,Camera,Stream,Started](){
        Stream->Tick(AC2::BlockOrigin(0x03fd));
        if(!Stream->AllReady()) {
            if(FPlatformTime::Seconds()-Started<90)return false;
            AddError(TEXT("Dungeon shadow fixture timed out"));return true;
        }
        TArray<UPointLightComponent*> Lights;
        for(TActorIterator<AActor> It(World);It;++It) {
            TArray<UPointLightComponent*> Found;It->GetComponents(Found);
            for(auto* Light:Found)if(Light->IsVisible())Lights.Add(Light);
        }
        // Load real cell lights, including more than the old eight-light cap.
        TestTrue(TEXT("Dungeon fixture exceeds the old shadow budget"),Lights.Num()>8);
        FAC2PreviewLighting RoomLight;
        const FVector BeyondRoom=AC2::BlockOrigin(0x03fd)+FVector(0,0,1000000);
        TestFalse(TEXT("An unplaced viewer above the room uses outdoor lighting"),Stream->InteriorLighting(BeyondRoom,RoomLight));
        TestTrue(TEXT("Authored geometry keeps its room lamps even when its bounds centre lies outside"),
            Stream->InteriorLighting(BeyondRoom,RoomLight,0x03fd0130) && !RoomLight.Lights.IsEmpty());
        for(auto* Light:Lights) {
            Camera->SetActorLocation(Light->GetComponentLocation());
            FAC2PreviewLighting Ambient;
            UpdateAC2WorldLighting(World,Ambient,[&](const FVector& P,FAC2PreviewLighting& L,uint32 Cell){return Stream->InteriorLighting(P,L,Cell);});
            for(auto* Other:Lights) {
                if(!Other->CastShadows) {
                    AddError(TEXT("Moving to another torch disables an existing light's shadows"));return true;
                }
            }
            TestTrue(TEXT("Whole-light distance fade retains the native influence volume"),
                Light->MaxDrawDistance-Light->MaxDistanceFadeRange>Light->AttenuationRadius);
        }
        AddInfo(FString::Printf(TEXT("Shadow ownership remained stable at %d native light positions"),Lights.Num()));
        return true;
    }));
    if(!GUsingNullRHI)
    {
        auto* View=NewObject<USceneCaptureComponent2D>(Camera);
        Camera->AddInstanceComponent(View);
        View->SetupAttachment(Camera->GetRootComponent());
        View->bCaptureEveryFrame=false;
        View->bCaptureOnMovement=false;
        View->bAlwaysPersistRenderingState=true;
        View->CaptureSource=ESceneCaptureSource::SCS_FinalColorLDR;
        View->RegisterComponent();
        auto* Target=NewObject<UTextureRenderTarget2D>(Camera);
        Target->InitCustomFormat(2560,1440,PF_B8G8R8A8,false);
        View->TextureTarget=Target;
        // Exercise the native landing room and the adjacent Sentinel encounter
        // with the same viewport size as the player report.
        for(uint32 Room:{0x03fd011du,0x03fd012bu})
        {
            ADD_LATENT_AUTOMATION_COMMAND(FFunctionLatentCommand([this,Stream,Room,Camera](){
                Stream->SetInteriorCell(Room);
                FVector Position;
                if(TestTrue(TEXT("Camera has a walkable shelter floor"),Stream->CellPosition(Room,Position)))
                    Camera->SetActorLocation(Position+FVector(0,0,45));
                return true;
            }));
            for(float Yaw:{0.f,90.f,180.f,270.f})
            {
                ADD_LATENT_AUTOMATION_COMMAND(FFunctionLatentCommand([World,View,Yaw](){
                    View->SetWorldRotation(FRotator(-5,Yaw,0));
                    World->SendAllEndOfFrameUpdates();
                    View->CaptureScene();
                    return true;
                }));
                ADD_LATENT_AUTOMATION_COMMAND(FWaitLatentCommand(.15f));
            }
            ADD_LATENT_AUTOMATION_COMMAND(FFunctionLatentCommand([this,Target](){
                TArray<FColor> Pixels;
                if(TestTrue(TEXT("Read rendered shelter room"),Target->GameThread_GetRenderTargetResource()->ReadPixels(Pixels)))
                    TestTrue(TEXT("Shelter capture contains lit geometry"),Pixels.ContainsByPredicate([](FColor C){return C.R>8 || C.G>8 || C.B>8;}));
                return true;
            }));
        }
    }
    ADD_LATENT_AUTOMATION_COMMAND(FFunctionLatentCommand([Stream,World](){
        Stream->Shutdown();World->DestroyWorld(false);GEngine->DestroyWorldContext(World);return true;
    }));
    return true;
}
#endif
