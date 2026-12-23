#include "AC2GameMode.h"
#include "AC2DisplayGamma.h"
#include "Camera/PlayerCameraManager.h"
#include "AC2GameInstance.h"
#include "AC2LoginProfiles.h"
#include "Kismet/GameplayStatics.h"
#include "AC2Performance.h"
#include "AC2NativeMaterial.h"
#include "AC2CellLighting.h"
#include "AC2CreatureCatalog.h"
#include "AC2Explorer.h"
#include "AC2CharacterUI.h"
#include "AC2GameUI.h"
#include "AC2ShortcutKeys.h"
#include "AC2Placement.h"
#include "AC2PortalSpace.h"
#include "AC2WorldGrid.h"
#include "Camera/CameraComponent.h"
#include "Components/CapsuleComponent.h"
#include "Components/InputComponent.h"
#include "Engine/Canvas.h"
#include "Engine/Engine.h"
#include "Engine/GameViewportClient.h"
#include "Engine/World.h"
#include "GameFramework/CharacterMovementComponent.h"
#include "GameFramework/PlayerInput.h"
#include "HAL/FileManager.h"
#include "Misc/CommandLine.h"
#include "Misc/FileHelper.h"
#include "Misc/Parse.h"
#include "Misc/Paths.h"
#include "UnrealClient.h"
#if WITH_EDITOR
#include "ShaderCompiler.h"
#endif

AAC2GameMode::AAC2GameMode()
{
    PrimaryActorTick.bCanEverTick = true;
    // Held items are separate actors. Resolve their sockets after the local
    // pawn has both sampled its pose and moved, just like remote actors in
    // Network::Tick. PrePhysics left weapons a frame behind a running hand.
    PrimaryActorTick.TickGroup = TG_PostPhysics;
    DefaultPawnClass = AAC2Explorer::StaticClass();
    PlayerControllerClass = AAC2PlayerController::StaticClass();
    HUDClass = AAC2HUD::StaticClass();
    DatDirectory = TEXT("../Asheron's Call 2 - Legions");
    StartBlock = TEXT("5667");
}
void AAC2GameMode::InitGame(const FString& MapName,const FString& Options,FString& ErrorMessage)
{
    Super::InitGame(MapName,Options,ErrorMessage);
    DatDirectory=AC2::ResolveDatDirectory(DatDirectory);
    if(auto* Instance=GetGameInstance<UAC2GameInstance>();Instance&&!Instance->DatDirectory.IsEmpty())DatDirectory=Instance->DatDirectory;
}
void AAC2GameMode::BeginPlay()
{
    Super::BeginPlay();
    // DAT materials already reproduce the native gamma-space lighting cascade.
    // Apply only the display gamma, as in our portrait captures; ACES, bloom and
    // exposure would grade that finished image a second time.
    if (auto* Viewport=GetWorld()->GetGameViewport())
    {
        DisplayGamma = FSceneViewExtensions::NewExtension<FAC2DisplayGamma>(GetWorld());
        // The controller test can exercise the Shipping shader under the development RHI debugger.
        const bool TestShippingGamma = FParse::Param(FCommandLine::Get(), TEXT("AC2TestShippingGamma")) &&
            FParse::Param(FCommandLine::Get(), TEXT("AC2ControllerSmoke"));
        Viewport->EngineShowFlags.SetTonemapper(TestShippingGamma);
        Viewport->EngineShowFlags.SetEyeAdaptation(false);
        Viewport->EngineShowFlags.SetBloom(false);
        Viewport->EngineShowFlags.SetColorGrading(false);
        Viewport->EngineShowFlags.SetMotionBlur(false);
    }
    bSmoke = FParse::Param(FCommandLine::Get(), TEXT("AC2Smoke"));
    bEnvironmentSmoke = FParse::Param(FCommandLine::Get(), TEXT("AC2EnvironmentSmoke")) || AC2Performance::Enabled();
    DatDirectory = AC2::ResolveDatDirectory(DatDirectory);
    if(auto* Instance=GetGameInstance<UAC2GameInstance>();Instance&&!Instance->DatDirectory.IsEmpty())
        DatDirectory=Instance->DatDirectory;
    Audio=MakeUnique<FAC2Audio>();
    Audio->Open(GetWorld(),DatDirectory);
    bUISmoke = FParse::Param(FCommandLine::Get(), TEXT("AC2UISmoke"));
    bMapSmoke = FParse::Param(FCommandLine::Get(), TEXT("AC2MapSmoke"));
    bControllerSmoke = FParse::Param(FCommandLine::Get(), TEXT("AC2ControllerSmoke"));
    const bool Online = FParse::Param(FCommandLine::Get(), TEXT("AC2Online"));
    CharacterDataReady = CharacterCatalog.Open(DatDirectory, CharacterError);
    if (!CharacterDataReady && CharacterError.IsEmpty())
        CharacterError = TEXT("The installed DATs use an unsupported character-data format.");
    FParse::Value(FCommandLine::Get(), TEXT("AC2Block="), StartBlock);
    FParse::Value(FCommandLine::Get(), TEXT("AC2Radius="), ViewRadius);
    ViewRadius = FMath::Clamp(ViewRadius, 1, 6);
    const bool Automated=bSmoke||bUISmoke||bMapSmoke||bEnvironmentSmoke||FParse::Param(FCommandLine::Get(),TEXT("AC2NetworkSmoke"));
    if(!Automated)return; // No world actors, sky or default avatar before login/selection.
    FrontEnd=false;LoginStarted=true;
    if(!OpenWorld())return;
    if(auto* P=Cast<AAC2Explorer>(GetWorld()->GetFirstPlayerController()->GetPawn()))
    {P->ApplyAvatar(0x470000cd,1,1);P->SetActorHiddenInGame(false);}
    if (Online)
    {
        CharacterUIStarted = true;
        bWaiting = true;
        Network = MakeUnique<FAC2Network>(this);
        if (auto* H = Cast<AAC2HUD>(GetWorld()->GetFirstPlayerController()->GetHUD()))
        { H->InitializeCharacterUI(); if(H->CharacterUI) H->CharacterUI->Open(SAC2CharacterUI::EScreen::Select); }
        if (auto* P = Cast<AAC2Explorer>(GetWorld()->GetFirstPlayerController()->GetPawn())) P->SetHeld(true);
        Network->Start();
        return;
    }
    if (!AC2::ParseBlock(StartBlock, InitialBlock) || !LoadBlock(InitialBlock))
    {
        if (bSmoke)
            FinishSmoke(false, TEXT("Invalid start block"));
    }
}
bool AAC2GameMode::OpenWorld()
{
    if(bReady)return true;
    FString Error;
    Stream = MakeUnique<FAC2WorldStream>();
    Stream->Radius = ViewRadius;
    Sky = MakeUnique<FAC2SkyRenderer>();
    if (!Stream->Open(GetWorld(), DatDirectory, Error) || !Sky->Open(GetWorld(), DatDirectory, Error))
    {
        Status = Error;
        UE_LOG(LogTemp, Error, TEXT("AC2 startup: %s"), *Error);
        if (bSmoke)
            FinishSmoke(false, Error);
        return false;
    }
    float Hour = 12;
    FParse::Value(FCommandLine::Get(), TEXT("AC2Hour="), Hour);
    Sky->SetHour(Hour);
    if (bSmoke)
    {
        Sky->TimeScale = 0;
        // The calendar may select an opaque storm that intentionally hides
        // every pre-fog layer. Use the same visible day as the sky render
        // regression and exercise forced precipitation separately.
        for (int32 I=0; I<32 && Sky->DayId()!=0x1a000002; ++I)
            Sky->SetWeather(I);
        if (Sky->DayId()!=0x1a000002)
        {
            FinishSmoke(false, TEXT("Missing native test sky day 1A000002"));
            return false;
        }
    }
    Far = MakeUnique<FAC2FarTerrain>();
    if (!Far->Open(GetWorld(), DatDirectory, Error))
    {
        UE_LOG(LogTemp, Warning, TEXT("AC2 distant terrain: %s"), *Error);
        Far.Reset();
    }
    Effects = MakeUnique<FAC2Effects>();
    Effects->Open(GetWorld(), DatDirectory);
    bReady = true;
    return true;
}
void AAC2GameMode::LeaveWorld()
{
    if(Audio){Audio->Music(0);Audio->Environment({},FVector::ZeroVector,true);Audio->Scenery({},true);Audio->SetGroove(0);}
    FrontEnd=true;SmokeAvatarEntering=false;OfflineDeparture=false;NetworkTravel=false;bWaiting=true;bRevealing=false;WaitingForExitAnimation=false;
    ArrivalRender.Reset();
    if(auto* PC=GetWorld()->GetFirstPlayerController())
        if(auto* P=Cast<AAC2Explorer>(PC->GetPawn())){P->SetHeld(true);P->SetActorHiddenInGame(true);}
    for(auto& M:Mobs)if(M.IsValid())M->Destroy();Mobs.Reset();Target=nullptr;
    if(Stream)Stream->Shutdown();
    Stream.Reset();Far.Reset();Effects.Reset();Sky.Reset();bReady=false;
    if(auto* PC=GetWorld()->GetFirstPlayerController())if(auto* H=Cast<AAC2HUD>(PC->GetHUD()))if(H->GameUI)H->GameUI->ClosePanels();
}
void AAC2GameMode::Recall()
{
    if(!InWorld())return;
    if(Network){Network->Recall();return;}
    auto* PC=GetWorld()->GetFirstPlayerController();
    auto* P=PC?Cast<AAC2Explorer>(PC->GetPawn()):nullptr;
    if(!P||bWaiting)return;
    // Offline has no server binding record; return to this session's safe start.
    uint32 Block=0;
    if(!AC2::ParseBlock(StartBlock,Block))return;
    P->SetDead(false);P->PlayBehavior(AC2Motion::Recall,AC2Motion::Melee);
    if(auto* C=Characters.Active()){C->Health=100;C->Vigor=100;}
    LoadBlock(Block);Notice=TEXT("Returning to offline start");
}
void AAC2GameMode::ShowLogin(const FString& Message)
{
    LeaveWorld();LoginStarted=true;CharacterUIStarted=true;
    if(auto* PC=GetWorld()->GetFirstPlayerController())
        if(auto* H=Cast<AAC2HUD>(PC->GetHUD()))
        {H->InitializeCharacterUI();if(H->CharacterUI)H->CharacterUI->Open(SAC2CharacterUI::EScreen::Login,Message);}
}
void AAC2GameMode::SignOut()
{
    Network.Reset();Characters=FAC2CharacterStore();ShowLogin();
}
void AAC2GameMode::Connect(const FAC2ConnectionSettings& Settings)
{
    if(!Settings.DatDirectory.IsEmpty() && !FPaths::IsSamePath(Settings.DatDirectory,DatDirectory))
    {
        FString Error;
        if(!FAC2LoginProfiles::ValidateData(Settings.DatDirectory,Error)){ShowLogin(Error);return;}
        auto* Instance=GetGameInstance<UAC2GameInstance>();
        if(!Instance){ShowLogin(TEXT("Cannot switch DAT folders in this session."));return;}
        Instance->DatDirectory=Settings.DatDirectory;Instance->AccountEndpoint=LastAccountEndpoint;
        Instance->PendingLogin=Settings;LeaveWorld();Network.Reset();
        UGameplayStatics::OpenLevel(this,FName(*UGameplayStatics::GetCurrentLevelName(this,true)));
        return;
    }
    if (!CharacterDataReady)
    {
        ShowLogin(CharacterError);
        return;
    }
    LastLogin.Host=Settings.Host;LastLogin.Port=Settings.Port;LastLogin.Account=Settings.Account;
    LastLogin.DirectLogin=Settings.DirectLogin;LastLogin.Protocol=Settings.Protocol;HasLastLogin=true;
    LastLogin.DatDirectory=DatDirectory;
    LeaveWorld();Network.Reset();Characters=FAC2CharacterStore();
    Network=MakeUnique<FAC2Network>(this);
    if(auto* H=Cast<AAC2HUD>(GetWorld()->GetFirstPlayerController()->GetHUD()))
        if(H->CharacterUI)H->CharacterUI->Open(SAC2CharacterUI::EScreen::Select);
    Network->Start(&Settings);
}
void AAC2GameMode::EndPlay(const EEndPlayReason::Type Reason)
{
    DisplayGamma.Reset();
    EnvironmentModel.Reset();
    Network.Reset();
    if (Stream)
        Stream->Shutdown();
    Far.Reset();
    Effects.Reset();
    Sky.Reset();
    Stream.Reset();
    Audio.Reset();
    Super::EndPlay(Reason);
}
bool AAC2GameMode::LoadBlock(uint32 Block)
{
    if (Network) { Notice=TEXT("Travel is controlled by the server."); return false; }
    if (!bReady)
        return false;
    FString Error;
    if (!Stream->Destination(Block, Destination, Error))
    {
        Status = Error;
        UE_LOG(LogTemp, Warning, TEXT("AC2 destination %04X: %s"), Block, *Error);
        return false;
    }
    PendingCell = 0;
    BeginOfflineTravel();
    UE_LOG(LogTemp, Display, TEXT("AC2 travel requested: %04X"), Block);
    return true;
}
bool AAC2GameMode::TravelToMap(FVector2D Land)
{
    if (!InWorld() || !bReady) { Notice = TEXT("Enter the world before using map travel."); return false; }
    FVector Point(Land.X * 2000., Land.Y * 2000., 0);
    uint32 Block;
    if (!AC2::WorldBlock(Point, Block)) { Notice = TEXT("That point is outside the world."); return false; }
    if (Network)
    {
        if (!Network->MapTravelEnabled) { Notice = TEXT("Map travel is available offline or on a local AC2E testing server."); return false; }
        Network->Chat(FString::Printf(TEXT("@maptravel %.5f %.5f"), Land.X, Land.Y));
        Notice = TEXT("Requesting map travel...");
        return true;
    }
    FString Error;
    if (!Stream->Destination(Block, Point, Error)) { Notice = Error; return false; }
    // Destination verifies the block and supplies a height hint. Preserve the clicked XY.
    Destination = FVector(Land.X * 2000., Land.Y * 2000., Point.Z);
    PendingCell = 0;
    BeginOfflineTravel();
    if (auto* PC = Cast<AAC2PlayerController>(GetWorld()->GetFirstPlayerController()))
        PC->SetCursor(bMap || !PC->WantsMouseLook());
    return true;
}
void AAC2GameMode::BeginOfflineTravel()
{
    auto* PC=GetWorld()->GetFirstPlayerController();
    auto* HUD=PC?Cast<AAC2HUD>(PC->GetHUD()):nullptr;
    const bool HasSource=InWorld() && !bWaiting && !bRevealing && Stream->AllReady();
    OfflineDeparture=HUD && HUD->PortalEffect && (HasSource || OfflineDeparture) && HUD->PortalEffect->HoldDeparture();
    bTeleport=bWaiting=true;bRevealing=false;ArrivalRender.Reset();
    Notice=TEXT("Traveling...");
    if(OfflineDeparture)
    {
        if(auto* P=Cast<AAC2Explorer>(PC->GetPawn())) P->SetHeld(true);
        return;
    }
    InteriorBlock=0;Stream->SetInteriorCell(PendingCell);StreamFocus=Destination;
    PositionViewer(PC);
}
void AAC2GameMode::PositionViewer(APlayerController *PC)
{
    if (!PC || !PC->GetPawn() || !bReady)
        return;
    if (auto *P = Cast<AAC2Explorer>(PC->GetPawn()))
    {
        P->SetHeld(true);
        P->SetActorLocation(Destination, false, nullptr, ETeleportType::TeleportPhysics);
        P->SetActorRotation(FRotator(0,45,0));
        P->SetWater(false, 0);
        P->SetFlying(false);
    }
    PC->SetControlRotation(FRotator(-5, 45, 0));
    if(auto* Controller=Cast<AAC2PlayerController>(PC))Controller->RestoreCursor();
}
void AAC2GameMode::CompleteTravel(const FVector &Position)
{
    auto *PC = GetWorld()->GetFirstPlayerController();
    auto *P = PC ? Cast<AAC2Explorer>(PC->GetPawn()) : nullptr;
    if (!P)
        return;
    P->GetCharacterMovement()->StopMovementImmediately();
    P->SetActorLocation(Position, false, nullptr, ETeleportType::TeleportPhysics);
    // Final camera/lighting and deferred render resources settle under portal space.
    P->SetHeld(true);
    bRevealing=true; ArrivalRender.Reset();
    LastSafe = Position;
    bWaiting = bTeleport = false;
    Notice = TEXT("Arrived");
    for (const auto &Mob : Mobs)
        if (Mob.IsValid())
            Mob->Destroy();
    Mobs.Reset();
    Target = nullptr;
    bSpawned = false;
    if (bSmoke)
        StageTime = 0;
    UE_LOG(LogTemp, Display, TEXT("AC2 clear landing: %s capsule=%g/%g"), *Position.ToString(),
           P->GetCapsuleComponent()->GetScaledCapsuleRadius(),
           P->GetCapsuleComponent()->GetScaledCapsuleHalfHeight());
}
bool AAC2GameMode::PlaceCharacter()
{
    auto *PC = GetWorld()->GetFirstPlayerController();
    auto *P = PC ? Cast<AAC2Explorer>(PC->GetPawn()) : nullptr;
    if (!P || !Stream || bWaiting)
        return false;
    const auto *Capsule = P->GetCapsuleComponent();
    const float Radius = Capsule->GetScaledCapsuleRadius(), Half = Capsule->GetScaledCapsuleHalfHeight();
    const FVector Center = P->GetActorLocation();
    if ((P->IsFlying() || P->IsSwimming()) && AC2::CapsuleClear(GetWorld(), Center, Radius, Half, P))
    {
        LastSafe = Center;
        return true;
    }
    // Resizing a Lugian/Empyrean must not embed the new capsule in a nearby wall or ceiling.
    for (int32 Ring = 0; Ring <= 4; ++Ring)
        for (int32 Angle = 0; Angle < (Ring ? 8 : 1); ++Angle)
        {
            FVector Candidate = Center + FRotator(0, Angle * 45, 0).Vector() * (Ring * 100);
            double Z;
            if (!Stream->GroundAt(Candidate, Z))
                continue;
            Candidate.Z = Z;
            FVector Landing;
            if (AC2::StandingPosition(GetWorld(), Candidate, Radius, Half, Landing, P))
            {
                P->SetActorLocation(Landing, false, nullptr, ETeleportType::TeleportPhysics);
                LastSafe = Landing;
                StreamFocus = Landing;
                return true;
            }
        }
    return false;
}
void AAC2GameMode::RestartPlayer(AController *Player)
{
    Super::RestartPlayer(Player);
    PositionViewer(Cast<APlayerController>(Player));
}
void AAC2GameMode::ToggleFlight()
{
    if (Network) return;
    auto *PC = GetWorld()->GetFirstPlayerController();
    auto *P = PC ? Cast<AAC2Explorer>(PC->GetPawn()) : nullptr;
    if (!P || !bReady)
        return;
    if (P->IsFlying())
    {
        double Z;
        if (!Stream->GroundAt(P->GetActorLocation(), Z))
        {
            Status = TEXT("No outdoor floor here. Stay in flight to cross this area.");
            return;
        }
        FVector Landing;
        const auto *Capsule = P->GetCapsuleComponent();
        if (!AC2::StandingPosition(GetWorld(), FVector(P->GetActorLocation().X, P->GetActorLocation().Y, Z),
                                   Capsule->GetScaledCapsuleRadius(), Capsule->GetScaledCapsuleHalfHeight(),
                                   Landing, P))
        {
            Notice = TEXT("No clear standing space below. Move away from the obstruction before landing.");
            return;
        }
        P->SetActorLocation(Landing, false, nullptr, ETeleportType::TeleportPhysics);
        P->GetCharacterMovement()->StopMovementImmediately();
        P->SetFlying(false);
    }
    else
        P->SetFlying(true);
}
void AAC2GameMode::SetHour(float Hour)
{
    if (Sky && FMath::IsFinite(Hour))
        Sky->SetHour(Hour);
}
bool AAC2GameMode::SceneReadyToReveal()
{
    bool ShadersReady=true;
#if WITH_EDITOR
    // The development launcher uses the editor runtime. First-use material
    // shaders may still be compiling after the mesh uploads have completed.
    ShadersReady=!GShaderCompilingManager || !GShaderCompilingManager->IsCompiling();
#endif
    uint32 Center=0;
    const bool LandscapeReady=Stream && Stream->AllReady() &&
        (!Stream->ExteriorVisible() || !Far ||
         (AC2::WorldBlock(StreamFocus,Center) && Far->Center()==Center));
    return ArrivalRender.Poll(ShadersReady && LandscapeReady && (!Network || Network->ArrivalCollisionReady()),
        Network?Network->ArrivalRevision():0);
}
void AAC2GameMode::UpdateEnvironment(float Delta)
{
    auto* PC=GetWorld()->GetFirstPlayerController();
    auto* P=PC?Cast<AAC2Explorer>(PC->GetPawn()):nullptr;
    if(!P || !Stream || !Sky)return;
    const auto* Capsule=P->GetCapsuleComponent();
    const FVector Feet=P->GetActorLocation()-FVector(0,0,Capsule->GetScaledCapsuleHalfHeight());
    TArray<FAC2FoliageContact> Contacts;
    Contacts.Add({P->GetUniqueID(),Feet,Capsule->GetScaledCapsuleRadius(),Capsule->GetScaledCapsuleHalfHeight()*2});
    if(Network)Network->AppendFoliageContacts(Contacts,Feet);
    UpdateAC2FoliageInteraction(GetWorld(),Contacts,Delta);
    // Use the viewing camera, not the swimming body's centre. Orbiting the
    // camera across the surface changes the native underwater light/fog mode.
    const FVector Viewer=PC->PlayerCameraManager?PC->PlayerCameraManager->GetCameraLocation():P->Camera->GetComponentLocation();
    const auto* Water=Stream->WaterDataAt(Viewer);
    Sky->SetWaterView(Water,Water?Water->Height-Viewer.Z/100:-1);
    FAC2SkyKey RoomFog;
    Sky->SetInteriorFog(Stream->InteriorFog(Viewer,RoomFog)?TOptional<FAC2SkyKey>(RoomFog):TOptional<FAC2SkyKey>());
    Sky->Update(Viewer, Delta, Network ? Network->ServerTime() : TOptional<double>());
    if (Far)
    {
        if (Stream->ExteriorVisible()) Far->Tick(StreamFocus, ViewRadius, Stream->AllReady());
        Far->SetVisible(Stream->ExteriorVisible());
        Stream->SetDistantWaterActive(Far->TileCount()>0);
        uint32 Center = 0;
        AC2::WorldBlock(StreamFocus, Center);
        Stream->SetDrawRadius(Far->Center() == Center ? ViewRadius : ViewRadius + 1);
    }
    RoofTime -= Delta;
    if (RoofTime <= 0)
    {
        RoofTime = .5f;
        FHitResult Hit;
        FCollisionQueryParams Q;
        Q.AddIgnoredActor(P);
        // A distant overhang above the entire local rain volume is not a roof here.
        bIndoors = InteriorBlock ||
                   GetWorld()->LineTraceSingleByObjectType(Hit, Viewer, Viewer + FVector(0, 0, FAC2Effects::RainCeilingCm),
                                                           FCollisionObjectQueryParams(ECC_WorldStatic), Q);
    }
    auto K = Sky->Lighting();
    FAC2PreviewLighting NativeLights;
    NativeLights.Ambient=K.AmbientColor*K.Ambient;
    FAC2PreviewLight NativeSun; NativeSun.Directional=true; NativeSun.Direction=K.LightDirection();
    NativeSun.Diffuse=K.DirectColor; NativeSun.Intensity=K.Direct; NativeLights.Lights.Add(NativeSun);
    UpdateAC2WorldLighting(GetWorld(),NativeLights,[&](const FVector& Position,FAC2PreviewLighting& Lights,uint32 Cell){return Stream->InteriorLighting(Position,Lights,Cell);});
    EffectSync -= Delta;
    if (EffectSync <= 0)
    {
        EffectSync = .5f;
        Effects->SyncSources(Stream->ParticleSources(P->GetActorLocation()));
    }
    const FRotationMatrix CameraFrame(PC->PlayerCameraManager?PC->PlayerCameraManager->GetCameraRotation():P->Camera->GetComponentRotation());
    Effects->Update(Viewer,CameraFrame.GetUnitAxis(EAxis::Y),CameraFrame.GetUnitAxis(EAxis::Z),
                    Delta, Sky->RainOverride >= 0 ? Sky->RainOverride : K.Rain, FVector(K.WindX, K.WindY, 0),
                    bIndoors || Sky->IsSubmerged(),nullptr,Stream.Get());
}
FAC2PreviewLighting AAC2GameMode::ParticleLightingAt(const FVector& Position) const
{
    FAC2PreviewLighting Result;
    if(!Stream || !Stream->InteriorLighting(Position,Result))
    {
        if(Sky)
        {
            const auto K=Sky->Lighting();Result.Ambient=K.AmbientColor*K.Ambient;
            FAC2PreviewLight Sun;Sun.Directional=true;Sun.Direction=K.LightDirection();
            Sun.Diffuse=K.DirectColor;Sun.Intensity=K.Direct;Result.Lights.Add(Sun);
        }
    }
    AppendAC2EffectLights(GetWorld(),Position,Result);
    return Result;
}
bool AAC2GameMode::HasGroundSupport(const AAC2Explorer* Player, double& Height) const
{
    if (!Player || !Stream) return false;
    const auto* Movement = Player->GetCharacterMovement();
    const auto& Floor = Movement->CurrentFloor;
    const auto* Support = Floor.HitResult.GetComponent();
    const auto* Capsule = Player->GetCapsuleComponent();
    const FVector Feet = Player->GetActorLocation() - FVector(0, 0, Capsule->GetScaledCapsuleHalfHeight());
    const float Radius = Capsule->GetScaledCapsuleRadius();
    const bool ContactIsNear = FVector::DistSquared2D(Feet, Floor.HitResult.ImpactPoint) <= FMath::Square(Radius + 5) &&
        FMath::Abs(Feet.Z - Floor.HitResult.ImpactPoint.Z) <= Movement->MaxStepHeight + Radius + 5;
    // Native room polygons can have narrow seams. The swept walking capsule
    // bridges them, while a ray through its centre misses. Do not undo a valid
    // walking step because that weaker query says there is no floor. A cached
    // contact from before a teleport or an unloaded room is not valid support.
    if (Movement->IsMovingOnGround() && !Movement->bJustTeleported &&
        Floor.IsWalkableFloor() && Floor.HitResult.IsValidBlockingHit() &&
        IsValid(Support) && Support->IsQueryCollisionEnabled() && ContactIsNear)
    {
        Height = Floor.HitResult.ImpactPoint.Z;
        return true;
    }
    return Stream->GroundAt(Player->GetActorLocation(), Height);
}
void AAC2GameMode::Tick(float Delta)
{
    AC2Performance::FScope Measurement(TEXT("world_tick"));
    Super::Tick(Delta);
    if(Audio)Audio->Tick(GetWorld()->GetTimeSeconds());
    if(!LoginStarted){
        if(auto* Instance=GetGameInstance<UAC2GameInstance>();Instance&&Instance->PendingLogin.IsSet()){
            auto Settings=MoveTemp(Instance->PendingLogin.GetValue());Instance->PendingLogin.Reset();
            LastAccountEndpoint=Instance->AccountEndpoint;ShowLogin();
            Connect(Settings);
            Settings.DirectPassword.Reset();Settings.Ticket.Reset();
        } else ShowLogin();
        return;
    }
    if(bControllerSmoke)ControllerSmokeTick(Delta);
    if(Network)Network->Tick(Delta);
    if(Network && Network->DataReload.IsSet()){
        auto Settings=MoveTemp(Network->DataReload.GetValue());Network->DataReload.Reset();
        Connect(Settings);Settings.DirectPassword.Reset();Settings.Ticket.Reset();return;
    }
    if(Network && Network->HasPlayerPose && !bReady)OpenWorld();
    if(!bReady)return;
    auto *PC = GetWorld()->GetFirstPlayerController();
    auto *P = PC ? Cast<AAC2Explorer>(PC->GetPawn()) : nullptr;
    if (!P)
        return;
    bool EnvironmentUpdated=false;
    auto* HUD=Cast<AAC2HUD>(PC->GetHUD());
    if(OfflineDeparture)
    {
        if(HUD && HUD->PortalEffect && HUD->PortalEffect->HoldDeparture())return;
        OfflineDeparture=false;InteriorBlock=0;Stream->SetInteriorCell(PendingCell);
        StreamFocus=Destination;PositionViewer(PC);
    }
    if (Network)
    {
        if(Network->IsWorld()&&!bWaiting&&!Network->NeedsPlacement)
        {
            uint32 Cell;
            if(Stream->InteriorCellAt(P->GetActorLocation()-FVector(0,0,P->GetCapsuleComponent()->GetScaledCapsuleHalfHeight()),Cell))
            {Network->SetCell(Cell);Stream->SetInteriorCell(Cell);}
            else if(!InteriorBlock && AC2::WorldBlock(P->GetActorLocation(),Cell))Network->SetCell((Cell<<16)|1);
        }
        if (!Network->HasPlayerPose) return;
        if (Network->NeedsPlacement && (!NetworkTravel || !Network->Feet.Equals(Destination, .01)))
        {
            if(InWorld() && !bWaiting && !bRevealing && HUD && HUD->PortalEffect && HUD->PortalEffect->HoldDeparture())
            {
                if(!P->IsHeld())P->SetHeld(true);
                return;
            }
            FString Error;
            if (!Stream->Destination(Network->Cell >> 16, Destination, Error))
            { Notice=Error; return; }
            // A second map request can replace an obstructed arrival while loading.
            Destination = Network->Feet;
            Network->FinishArrivalEffect();
            WaitingForExitAnimation=false;
            NetworkTravel=true; bWaiting=true; bTeleport=false; PendingCell=0;
            bRevealing=false; ArrivalRender.Reset();
            InteriorBlock=(Network->Cell & 65535)>=256 ? Network->Cell>>16 : 0;
            Stream->SetInteriorCell(Network->Cell);
            StreamFocus=AC2::BlockOrigin(Network->Cell>>16)+FVector(8000,8000,Network->Feet.Z);
            P->SetHeld(true); P->SetActorLocation(Network->Feet+FVector(0,0,P->GetCapsuleComponent()->GetScaledCapsuleHalfHeight()));
        }
        if (NetworkTravel)
        {
            Stream->Tick(StreamFocus);
            // Distant terrain and native sky must progress during the loading
            // hold, not start building after the player is already released.
            UpdateEnvironment(Delta);
            EnvironmentUpdated=true;
            if (!SceneReadyToReveal()) return;
            const auto* Capsule = P->GetCapsuleComponent();
            FVector Center;
            if (!Stream->NetworkLanding(Network->Feet, Network->Cell, Capsule->GetScaledCapsuleRadius(),
                                        Capsule->GetScaledCapsuleHalfHeight(), Center, P))
            { Notice=TEXT("No clear arrival space near the server position."); return; }
            const FVector LandedFeet = Center - FVector(0,0,Capsule->GetScaledCapsuleHalfHeight());
            UE_LOG(LogTemp, Display, TEXT("AC2 network landing: cell=%08X correction=%s capsule=%g/%g"),
                   Network->Cell, *(LandedFeet-Network->Feet).ToString(), Capsule->GetScaledCapsuleRadius(), Capsule->GetScaledCapsuleHalfHeight());
            Network->Feet = LandedFeet;
            uint32 ArrivalCell;
            if (InteriorBlock && Stream->InteriorCellAt(LandedFeet, ArrivalCell)) Network->SetCell(ArrivalCell);
            P->GetCharacterMovement()->StopMovementImmediately();
            P->SetActorLocation(Center,false,nullptr,ETeleportType::TeleportPhysics);
            P->SetActorRotation(FRotator(0,90-Network->Heading,0));
            PC->SetControlRotation(FRotator(-5,90-Network->Heading,0));
            P->SetHeld(true); LastSafe=Center; bWaiting=false; NetworkTravel=false; InteriorGrace=2;
            bRevealing=true; ArrivalRender.Reset();
            if(FrontEnd)if(auto* H=Cast<AAC2HUD>(PC->GetHUD()))if(H->GameUI)H->GameUI->RestoreOptions();
            FrontEnd=false;P->SetActorHiddenInGame(false);
            // Landing is only the first part of arrival. Keep the server's
            // player inactive until the final rendered scene is revealed.
            Network->NeedsPlacement=false;
        }
    }
    FVector Here = P->GetActorLocation();
    AudioEnvironmentSync-=Delta;
    if(Audio && !FrontEnd && !bWaiting && AudioEnvironmentSync<=0){
        AudioEnvironmentSync=.25f;
        Audio->Environment(Stream->AmbientPoints(Here),Here,Stream->PlayerOutside());
        const float Hour=MapHour();
        Audio->Scenery(Stream->SoundSources(),Hour>=6 && Hour<18);
    }
    else if(Audio && (FrontEnd || bWaiting))Audio->Scenery({},true);
    AudioGrooveSync-=Delta;
    if(Audio && !FrontEnd && AudioGrooveSync<=0){
        AudioGrooveSync=2;
        Audio->SetGroove(Network?Network->MusicGroove():0);
    }
    if (!bWaiting && !CharacterUIStarted && (bUISmoke || bMapSmoke))
    {
        if (HUD)
        {
            HUD->InitializeCharacterUI();
            if (HUD->CharacterUI)
            {
                CharacterUIStarted = true;
                HUD->CharacterUI->Open(Characters.Characters.IsEmpty() ? SAC2CharacterUI::EScreen::Create
                                                                       : SAC2CharacterUI::EScreen::Select);
            }
        }
    }
    if(SmokeAvatarEntering&&!bWaiting)
    {
        SmokeAvatarEntering=false;FrontEnd=false;P->SetActorHiddenInGame(false);P->SetDead(false);P->SetHeld(bRevealing);
        if(auto* H=Cast<AAC2HUD>(PC->GetHUD()))if(H->GameUI)H->GameUI->RestoreOptions();
        if(auto* H=Cast<AAC2HUD>(PC->GetHUD()))if(H->CharacterUI)H->CharacterUI->NetworkEntered();
    }
    if (bUISmoke)
        UISmokeTick(Delta);
    if (bMapSmoke)
        MapSmokeTick(Delta);
    AttackCooldown = FMath::Max(0.f, AttackCooldown - Delta);
    if (!bWaiting)
    {
        uint32 Inside;
        if (Stream->InteriorAt(Here, Inside))
        {
            InteriorBlock = Inside;
            InteriorGrace = 2;
            uint32 Cell;
            if (Stream->InteriorCellAt(Here - FVector(0,0,P->GetCapsuleComponent()->GetScaledCapsuleHalfHeight()), Cell))
                Stream->SetInteriorCell(Cell);

            StreamFocus = AC2::BlockOrigin(Inside) + FVector(8000, 8000, Here.Z);
        }
        else if (InteriorBlock)
        {
            InteriorGrace -= Delta;
            if (InteriorGrace <= 0)
            { InteriorBlock = 0; Stream->SetInteriorCell(0); }
        }
        if (InteriorBlock)
        {
            double Floor;
            if (!P->IsFlying() && !HasGroundSupport(P, Floor))
            {
                P->SetActorLocation(LastSafe);
                P->GetCharacterMovement()->StopMovementImmediately();
            }
            else
                LastSafe = Here;
        }
    }
    if (!bWaiting && !InteriorBlock)
    {
        uint32 Block;
        if (!AC2::WorldBlock(Here, Block))
        {
            P->SetActorLocation(LastSafe);
            P->GetCharacterMovement()->StopMovementImmediately();
            Here = LastSafe;
        }
        else if (!Stream->ReadyAt(Here))
        {
            StreamFocus = Here;
            bWaiting = true;
            P->SetHeld(true);
            P->SetActorLocation(LastSafe);
        }
        else
        {
            double Ground;
            if (!P->IsFlying() && (!HasGroundSupport(P, Ground) || Here.Z < Ground - 150))
            {
                P->SetActorLocation(LastSafe);
                P->GetCharacterMovement()->StopMovementImmediately();
                Here = LastSafe;
            }
            else
                LastSafe = Here;
            StreamFocus = Here;
        }
    }
    Stream->Tick(StreamFocus);
    if(!EnvironmentUpdated)UpdateEnvironment(Delta);
    if (PendingCell && SceneReadyToReveal())
    {
        FVector Cell;
        if (Stream->CellPosition(PendingCell, Cell))
        {
            CompleteTravel(Cell);
            InteriorBlock = PendingCell >> 16;
            InteriorGrace = 2;
            float BestDistance = -1, BestYaw = 0;
            FVector Eye = Cell + FVector(0, 0, 78);
            FCollisionQueryParams Q;
            Q.AddIgnoredActor(P);
            for (int32 Angle = 0; Angle < 8; ++Angle)
            {
                FVector End = Eye + FRotator(0, Angle * 45, 0).Vector() * 2500;
                FHitResult Hit;
                float Distance = GetWorld()->LineTraceSingleByObjectType(
                                     Hit, Eye, End, FCollisionObjectQueryParams(ECC_WorldStatic), Q)
                                     ? Hit.Distance
                                     : 2500;
                if (Distance > BestDistance)
                {
                    BestDistance = Distance;
                    BestYaw = Angle * 45;
                }
            }
            PC->SetControlRotation(FRotator(0, BestYaw, 0));
            P->SetActorRotation(FRotator(0, BestYaw, 0));
            Notice = FString::Printf(TEXT("Interior %08X"), PendingCell);
        }
        else
            Notice = TEXT("Cell has no clear landing; choosing a safe outdoor position");
        PendingCell = 0;
    }
    if (bWaiting && !PendingCell && Stream->ReadyAt(StreamFocus))
    {
        if (bTeleport)
        {
            if (SceneReadyToReveal())
            {
                FVector Landing;
                const auto *Capsule = P->GetCapsuleComponent();
                if (Stream->LandingPosition(StreamFocus, Landing, Capsule->GetScaledCapsuleRadius(),
                                            Capsule->GetScaledCapsuleHalfHeight()))
                    CompleteTravel(Landing);
                else
                    Notice = TEXT("No clear landing in this block. Choose another destination.");
            }
        }
        else
        {
            double Z = 0;
            if ((P->IsFlying() || Stream->GroundAt(StreamFocus, Z)) &&
                AC2::CapsuleClear(GetWorld(), StreamFocus, P->GetCapsuleComponent()->GetScaledCapsuleRadius(),
                                  P->GetCapsuleComponent()->GetScaledCapsuleHalfHeight(), P))
            {
                P->SetActorLocation(StreamFocus, false, nullptr, ETeleportType::TeleportPhysics);
                P->SetHeld(false);
                LastSafe = StreamFocus;
                bWaiting = false;
            }
        }
    }
    double Water = 0;
    const bool Wet = !InteriorBlock && Stream->WaterAt(P->GetActorLocation(), Water);
    P->UpdateWater(Wet, Water);
    if(bRevealing && SceneReadyToReveal())
    {
        bRevealing=false;
        if(Network)Network->SceneComplete();
        // The server can activate the destination under cover. Keep the
        // avatar's arrival effect visible through emergence.
        WaitingForExitAnimation=true;
        UE_LOG(LogTemp,Display,TEXT("AC2 portal destination ready: %s distant=%d frame=%llu"),
            *Stream->Status(),Far?Far->TileCount():0,GFrameCounter);
    }
    if(WaitingForExitAnimation && !bWaiting && !WantsPortalSpace() &&
       (!HUD || !HUD->PortalEffect || !HUD->PortalEffect->Active()))
    {
        WaitingForExitAnimation=false;
        if (Network) Network->FinishArrivalEffect();
        P->SetHeld(false);
    }
    for (int32 I = Mobs.Num() - 1; I >= 0; --I)
        if (!Mobs[I].IsValid())
            Mobs.RemoveAtSwap(I);
        else if (FVector::Dist2D(Mobs[I]->GetActorLocation(), P->GetActorLocation()) > 22000)
        {
            Mobs[I]->Destroy();
            Mobs.RemoveAtSwap(I);
        }
        else
            Mobs[I]->SetViewerDistance(FVector::Dist(Mobs[I]->GetActorLocation(), P->GetActorLocation()));
    if (Target && (!IsValid(Target) || Target->Health <= 0))
        Target = nullptr;
    if (!Network && !bEnvironmentSmoke && !bSpawned && Stream->AllReady() && !bWaiting)
    {
        bSpawned = true;
        CreatureIndex = 0;
        for (int32 I = 0; I < (InteriorBlock ? 3 : UE_ARRAY_COUNT(AC2CreaturePreviews)); ++I)
            SpawnMob();
    }

    const int32 Hour = int32(Sky->Hour()), Minute = int32((Sky->Hour() - Hour) * 60);
    Status = FString::Printf(TEXT("%s\n%s | %02d:%02d | native sky %08X (%d objects)%s"), *Stream->Status(),
                             P->IsFlying()     ? TEXT("FLY")
                             : P->IsSwimming() ? TEXT("SWIM")
                                               : TEXT("WALK"),
                             Hour, Minute, Sky->DayId(), Sky->ObjectCount(),
                             bWaiting ? (Stream->FailedAt(StreamFocus)
                                             ? TEXT(" | block unavailable; use AC2Block to travel")
                                             : TEXT(" | loading nearby ground"))
                                      : TEXT(""));
    Status +=
        FString::Printf(TEXT("\n%d water / %d interior cells / %d distant tiles / %d NPCs / %d particles%s"),
                        Stream->WaterCount(), Stream->InteriorCount(), Far ? Far->TileCount() : 0, Mobs.Num(),
                        Effects->Count(), bIndoors ? TEXT(" | indoors") : TEXT(""));
    Status += FString::Printf(TEXT(" / %d scenery FX systems / %d native particles"), Effects->SourceCount(),
                              Effects->NativeCount());
    if (bSmoke)
        SmokeTick(Delta);
    if (bEnvironmentSmoke)
        EnvironmentSmokeTick(Delta);
}
void AAC2GameMode::SmokeTick(float Delta)
{
    SmokeTime += Delta;
    StageTime += Delta;
    auto *PC = GetWorld()->GetFirstPlayerController();
    auto *P = Cast<AAC2Explorer>(PC->GetPawn());
    if (SmokeTime > 150)
    {
        FinishSmoke(false, TEXT("Streaming smoke exceeded 150 seconds"));
        return;
    }
    // Portal arrival holds the pawn until render resources have settled. Start movement checks after release.
    if (bRevealing || WaitingForExitAnimation) { StageTime = 0; return; }
    if (SmokeStage == 0 && Stream->AllReady() && !bWaiting && StageTime > 2)
    {
        double Z;
        if (!Stream->GroundAt(P->GetActorLocation(), Z) || !P->GetCharacterMovement()->IsMovingOnGround() ||
            Sky->ObjectCount() == 0 || Stream->SceneryCount() == 0 || Stream->GrassBatchCount() == 0 ||
            !P->HasModel() || Mobs.IsEmpty() || !Stream->GrassDepthReady())
        {
            FinishSmoke(false, FString::Printf(TEXT("Initial scene: floor=%d grounded=%d sky=%d scenery=%d grass=%d avatar=%d mobs=%d grassDepth=%d"), Stream->GroundAt(P->GetActorLocation(), Z), P->GetCharacterMovement()->IsMovingOnGround(), Sky->ObjectCount(), Stream->SceneryCount(), Stream->GrassBatchCount(), P->HasModel(), Mobs.Num(), Stream->GrassDepthReady()));
            return;
        }
        const uint32 Surface = Stream->MotionTerrain(P->GetActorLocation(),true);
        if ((Surface >> 24) != 0x81)
        {
            FinishSmoke(false, FString::Printf(TEXT("No landscape motion property at block %04X"), InitialBlock));
            return;
        }
        UE_LOG(LogTemp, Display, TEXT("AC2 world smoke: walking floor, uploaded grass and native sky PASS (terrain %08X)"), Surface);
        auto *HUD = Cast<AAC2HUD>(PC->GetHUD());
        if (!HUD || !HUD->GameUI)
        {
            FinishSmoke(false, TEXT("Native HUD art unavailable"));
            return;
        }
        HUD->GameUI->ToggleMap();
        if (!bMap)
        {
            FinishSmoke(false, TEXT("HUD action dispatch failed"));
            return;
        }
        HUD->GameUI->ToggleMap();
        TargetNext();
        if (!Target)
        {
            FinishSmoke(false, TEXT("Offline target missing"));
            return;
        }
        // The fixed eastward offset crosses solid scenery at C654. Require a
        // walkable, unobstructed spot in melee range before testing the hit.
        const FVector Spawn = P->GetActorLocation();
        const auto* PlayerCapsule = P->GetCapsuleComponent();
        const auto* Capsule = Target->GetCapsuleComponent();
        FCollisionQueryParams Query;
        Query.AddIgnoredActor(P);
        bool Placed = false;
        // The spawn itself can be a tiny pocket between several trunks.
        // Stay in this block and find room for both capsules and the next walk.
        for (int32 Site = 0; Site <= 16 && !Placed; ++Site)
        {
            FVector Start = Spawn;
            const FVector Preferred = Spawn + FRotator(0, 45 * Site, 0).Vector() * (Site <= 8 ? 800 : 1600);
            if (Site && !Stream->LandingPosition(Preferred, Start, PlayerCapsule->GetScaledCapsuleRadius(),
                                                  PlayerCapsule->GetScaledCapsuleHalfHeight()))
                continue;
            double Water;
            if (Stream->WaterAt(Start, Water) && Water > Start.Z - PlayerCapsule->GetScaledCapsuleHalfHeight())
                continue;
            if (GetWorld()->LineTraceTestByObjectType(Start, Start + FVector(0, 250, 0),
                                                       FCollisionObjectQueryParams(ECC_WorldStatic), Query))
                continue;
            for (int32 I = 0; I < 16; ++I)
            {
                FVector Spot;
                FVector Hint = Start + FRotator(0, -22.5 * I, 0).Vector() * 190;
                double FloorZ;
                if (!Stream->GroundAt(Hint, FloorZ)) continue;
                Hint.Z = FloorZ;
                if (!AC2::StandingPosition(GetWorld(), Hint, Capsule->GetScaledCapsuleRadius(),
                                           Capsule->GetScaledCapsuleHalfHeight(), Spot, Target) ||
                    FVector::Distance(Start, Spot) > 350 ||
                    GetWorld()->LineTraceTestByObjectType(Start, Spot, FCollisionObjectQueryParams(ECC_WorldStatic), Query))
                    continue;
                if (Site) P->SetActorLocation(Start, false, nullptr, ETeleportType::TeleportPhysics);
                Target->PlaceAt(Spot);
                Placed = true;
                break;
            }
        }
        if (!Placed)
        {
            FinishSmoke(false, TEXT("No clear melee position near the starting point"));
            return;
        }
        Attack();
        if (Target->Health != 75)
        {
            FinishSmoke(false, FString::Printf(TEXT("Offline hit failed: %s, health=%d held=%d cooldown=%.2f"),
                *Notice, int32(Target->Health), P->IsHeld(), AttackCooldown));
            return;
        }
        CastBurst();
        Rain(1);
        FScreenshotRequest::RequestScreenshot(
            FPaths::Combine(FPaths::ProjectSavedDir(), TEXT("Screenshots/AC2Player.png")), true, false);
        SmokeStart = P->GetActorLocation();
        SmokeStage = 8;
        StageTime = 0;
    }
    else if (SmokeStage == 8)
    {
        if (StageTime < 1)
            P->AddMovementInput(FVector::YAxisVector, 1);
        else if (StageTime > 1.5f)
        {
            // Native backward/strafe walking is slower than the old fixed 650 cm/s.
            if (FVector::Dist2D(SmokeStart, P->GetActorLocation()) < 90 ||
                !P->GetCharacterMovement()->IsMovingOnGround())
            {
                FinishSmoke(false, FString::Printf(TEXT("Ground walking: %.1f cm, supported=%d"),
                    FVector::Dist2D(SmokeStart,P->GetActorLocation()),P->GetCharacterMovement()->IsMovingOnGround()));
                return;
            }
            SmokeStart = P->GetActorLocation();
            P->Jump();
            SmokeStage = 9;
            StageTime = 0;
        }
    }
    else if (SmokeStage == 9)
    {
        bSmokeJumped |= P->GetCharacterMovement()->IsFalling() && P->GetActorLocation().Z > SmokeStart.Z + 30;
        if (StageTime > 2)
        {
            if (!bSmokeJumped || !P->GetCharacterMovement()->IsMovingOnGround())
            {
                FinishSmoke(false, TEXT("Jump and landing did not complete"));
                return;
            }
            if (Effects->Count() == 0 || !Far || Far->TileCount() == 0)
            {
                FinishSmoke(false, TEXT("Weather particles or distant terrain missing"));
                return;
            }
            Rain(-1);
            UE_LOG(LogTemp, Display,
                   TEXT("AC2 world smoke: ground movement, native body, local combat, weather particles, "
                        "distant LOD, "
                        "jump and landing PASS"));
            SmokeStart = P->GetActorLocation();
            P->SetFlying(true);
            P->SetActorLocation(SmokeStart + FVector(0, 0, 20000));
            SmokeStage = 1;
            StageTime = 0;
        }
    }
    else if (SmokeStage == 1)
    {
        if (P->GetActorLocation().X < SmokeStart.X + AC2::BlockCentimetres * 2.2)
            P->AddMovementInput(FVector::XAxisVector, 1);
        else
        {
            P->GetCharacterMovement()->StopMovementImmediately();
            if (Stream->AllReady() && !bWaiting)
            {
                if (Stream->UnloadedTotal == 0)
                {
                    FinishSmoke(false, TEXT("Distant blocks were not unloaded"));
                    return;
                }
                UE_LOG(LogTemp, Display, TEXT("AC2 world smoke: continuous block crossing PASS; %s"),
                       *Stream->Status());
                LoadBlock(0x9882);
                SmokeStage = 2;
                StageTime = 0;
            }
        }
    }
    else if (SmokeStage == 2 && Stream->AllReady() && !bWaiting)
    {
        double Z;
        if (!Stream->GroundAt(P->GetActorLocation(), Z))
        {
            FinishSmoke(false, TEXT("Destination collision missing"));
            return;
        }
        if (Stream->ResidentCount() > FMath::Square(2 * (ViewRadius + 1) + 1))
        {
            FinishSmoke(false, TEXT("Residency exceeded bound"));
            return;
        }
        UE_LOG(LogTemp, Display, TEXT("AC2 world smoke: distant travel and bounded residency PASS; %s"),
               *Stream->Status());
        LoadBlock(InitialBlock);
        SmokeStage = 3;
        StageTime = 0;
    }
    else if (SmokeStage == 3 && Stream->AllReady() && !bWaiting)
    {
        P->SetFlying(true);
        P->SetActorLocation(P->GetActorLocation() + FVector(-1500, -1500, 2200));
        PC->SetControlRotation(FRotator(-8, 45, 0));
        GEngine->ForceGarbageCollection(true);
        Rain(.25f); // Exercise light rain as well as the earlier full-strength storm.
        SmokeStage = 4;
        StageTime = 0;
    }
    else if (SmokeStage == 4 && StageTime > 3)
    {
        if (Effects->RainCount() <= 0)
        {
            FHitResult Roof;
            const FVector Eye=PC->PlayerCameraManager?PC->PlayerCameraManager->GetCameraLocation():P->Camera->GetComponentLocation();
            FCollisionQueryParams Query;
            Query.AddIgnoredActor(P);
            GetWorld()->LineTraceSingleByObjectType(Roof,Eye,Eye+FVector(0,0,FAC2Effects::RainCeilingCm),
                FCollisionObjectQueryParams(ECC_WorldStatic),Query);
            FinishSmoke(false, FString::Printf(TEXT("Outdoor rain emission failed: camera=%s underwater=%d interior=%04X roof=%s component=%s height=%.1f bounds=%s"),
                *Eye.ToString(),Sky->IsSubmerged(),InteriorBlock,*GetNameSafe(Roof.GetActor()),*GetNameSafe(Roof.GetComponent()),
                Roof.Distance,Roof.GetComponent()?*Roof.GetComponent()->Bounds.ToString():TEXT("none")));
            return;
        }
        UE_LOG(LogTemp, Display,
               TEXT("AC2 world smoke: post-unload garbage collection and outdoor rain PASS (%d streaks)"),
               Effects->RainCount());
        FScreenshotRequest::RequestScreenshot(
            FPaths::Combine(FPaths::ProjectSavedDir(), TEXT("Screenshots/AC2World.png")), true, false);
        SmokeStage = 5;
        StageTime = 0;
    }
    else if (SmokeStage == 5 && StageTime > 2)
    {
        Rain(-1);
        Sky->SetHour(0);
        SmokeStage = 6;
        StageTime = 0;
    }
    else if (SmokeStage == 6 && StageTime > 3)
    {
        FScreenshotRequest::OnScreenshotRequestProcessed().AddWeakLambda(this, [this]() {
            if (SmokeStage == 7)
            {
                Sky->SetHour(12);
                LoadBlock(0x5561);
                SmokeStage = 10;
                StageTime = 0;
            }
        });
        FScreenshotRequest::RequestScreenshot(
            FPaths::Combine(FPaths::ProjectSavedDir(), TEXT("Screenshots/AC2WorldNight.png")), true, false);
        SmokeStage = 7;
    }
    else if (SmokeStage == 10 && Stream->AllReady() && !bWaiting && StageTime > 3)
    {
        if (Stream->WaterCount() == 0 || !P->IsSwimming())
        {
            FinishSmoke(false, TEXT("Native water/swimming missing at 5561"));
            return;
        }
        const FVector Feet = P->GetActorLocation() - FVector(0,0,P->GetCapsuleComponent()->GetScaledCapsuleHalfHeight());
        const uint32 Surface = Stream->MotionTerrain(Feet,true);
        if (Surface != 0x8100000c || Stream->MotionTerrain(Feet,false) != Surface)
        {
            FinishSmoke(false, FString::Printf(TEXT("Expected native water terrain at 5561, got %08X"),Surface));
            return;
        }
        UE_LOG(LogTemp, Display, TEXT("AC2 world smoke: native water and buoyancy PASS (terrain %08X)"),Surface);
        PC->SetControlRotation(FRotator(-15, 180, 0));
        FScreenshotRequest::RequestScreenshot(
            FPaths::Combine(FPaths::ProjectSavedDir(), TEXT("Screenshots/AC2Water.png")), true, false);
        SmokeStage = 11;
        StageTime = 0;
    }
    else if (SmokeStage == 11 && StageTime > 2)
    {
        LoadCell(0x58700100);
        SmokeStage = 12;
        StageTime = 0;
    }
    else if (SmokeStage == 12 && Stream->AllReady() && !bWaiting && StageTime > 3)
    {
        double Z;
        if (InteriorBlock != 0x5870 || Stream->InteriorCount() == 0 ||
            !Stream->GroundAt(P->GetActorLocation(), Z) || !P->GetCharacterMovement()->IsMovingOnGround())
        {
            FinishSmoke(false,
                        FString::Printf(TEXT("Interior render/collision/travel failed: owner=%04X cells=%d "
                                             "movement=%d notice=%s position=%s"),
                                        InteriorBlock, Stream->InteriorCount(),
                                        int32(P->GetCharacterMovement()->MovementMode), *Notice,
                                        *P->GetActorLocation().ToString()));
            return;
        }
        UE_LOG(LogTemp, Display,
               TEXT("AC2 world smoke: native interior render and walking floor PASS (%d cells)"),
               Stream->InteriorCount());
        P->ToggleView();
        FScreenshotRequest::RequestScreenshot(
            FPaths::Combine(FPaths::ProjectSavedDir(), TEXT("Screenshots/AC2Interior.png")), true, false);
        SmokeStage = 13;
        StageTime = 0;
    }
    else if (SmokeStage == 13 && StageTime > 2)
    {
        LoadCell(SmokeDungeonCell);
        Rain(1);
        SmokeStage = 15;
        StageTime = 0;
    }
    else if (SmokeStage == 15 && Stream->AllReady() && !bWaiting && StageTime > 3)
    {
        double Z;
        if (InteriorBlock != (SmokeDungeonCell >> 16) || !Stream->GroundAt(P->GetActorLocation(), Z) ||
            Stream->InteriorCount() < 20 || !P->GetCharacterMovement()->IsMovingOnGround())
        {
            FinishSmoke(false, TEXT("Dungeon cell population/floor missing"));
            return;
        }
        if (Mobs.IsEmpty())
        {
            FinishSmoke(false, TEXT("Dungeon offline NPC population missing"));
            return;
        }
        for (const auto &Mob : Mobs)
            if (!Mob.IsValid() || !Mob->GetCharacterMovement()->IsMovingOnGround() ||
                !AC2::CapsuleClear(GetWorld(), Mob->GetActorLocation() + FVector(0, 0, 1),
                                   Mob->GetCapsuleComponent()->GetScaledCapsuleRadius() - 1,
                                   Mob->GetCapsuleComponent()->GetScaledCapsuleHalfHeight() - 1, Mob.Get()))
            {
                FinishSmoke(false, TEXT("Dungeon NPC did not settle on a clear floor"));
                return;
            }
        const uint32 RoomTerrain = Stream->MotionTerrain(P->GetActorLocation(),false,SmokeDungeonCell);
        if (RoomTerrain != 0x81000011)
        {
            FinishSmoke(false, FString::Printf(TEXT("Missing dungeon physics material at %08X, got %08X"),SmokeDungeonCell,RoomTerrain));
            return;
        }
        UE_LOG(LogTemp, Display, TEXT("AC2 world smoke: %d grounded dungeon NPCs PASS (terrain %08X)"), Mobs.Num(),RoomTerrain);
        if (Effects->RainCount() != 0 || !bIndoors)
        {
            FinishSmoke(false, TEXT("Dungeon precipitation suppression failed"));
            return;
        }
        Rain(-1);
        FScreenshotRequest::RequestScreenshot(
            FPaths::Combine(FPaths::ProjectSavedDir(), TEXT("Screenshots/AC2Dungeon.png")), true, false);
        SmokeStart = P->GetActorLocation();
        SmokeStage = 16;
        StageTime = 0;
    }
    else if (SmokeStage == 16 && StageTime < .7f)
        P->AddMovementInput(PC->GetControlRotation().Vector(), 1);
    else if (SmokeStage == 16 && StageTime > 2)
    {
        if (FVector::Dist2D(SmokeStart, P->GetActorLocation()) < 100 ||
            !P->GetCharacterMovement()->IsMovingOnGround())
        {
            FinishSmoke(false, TEXT("Dungeon walking did not remain supported"));
            return;
        }
        UE_LOG(LogTemp, Display, TEXT("AC2 world smoke: settled dungeon travel and corridor walking PASS"));
        LoadBlock(0xc654);
        SmokeStage = 17;
        StageTime = 0;
    }
    else if (SmokeStage == 17 && Stream->AllReady() && !bWaiting && StageTime > 3)
    {
        auto Sources = Stream->ParticleSources(P->GetActorLocation());
        if (Sources.IsEmpty() || Effects->SourceCount() == 0)
        {
            FinishSmoke(false, TEXT("C654 native scenery startup FX missing"));
            return;
        }
        P->SetFlying(true);
        const FVector Fire = Sources[0].Frame.GetLocation();
        P->SetActorLocation(Fire + FVector(-600, -600, 250));
        PC->SetControlRotation((Fire - P->GetActorLocation()).Rotation());
        if (auto *Controller = Cast<AAC2PlayerController>(PC))
            Controller->SetCursor(true);
        SmokeStage = 18;
        StageTime = 0;
    }
    else if (SmokeStage == 18 && StageTime > 2)
    {
        if (Effects->NativeCount() == 0)
        {
            FinishSmoke(false, TEXT("Scenery emitters did not produce native particles"));
            return;
        }
        TSet<uint32> Species;
        for (const auto &Mob : Mobs)
            if (Mob.IsValid() && Mob->HasAnimation() && Mob->MovementAnimationUpdates() > 10)
            {
                Species.Add(Mob->VisualId);
                UE_LOG(LogTemp, Display, TEXT("AC2 walking creature %08X: %d moving pose updates"),
                       Mob->VisualId, Mob->MovementAnimationUpdates());
            }
        if (Species.Num() != UE_ARRAY_COUNT(AC2CreaturePreviews) || !Stream->GrassDepthReady())
        {
            FString Missing;
            for (const auto &Creature : AC2CreaturePreviews)
                if (!Species.Contains(Creature.Visual))
                    Missing += FString::Printf(TEXT(" %s(%08X)"), Creature.Name, Creature.Visual);
            FinishSmoke(false, FString::Printf(TEXT("Creature locomotion missing:%s, grass depth ready=%d"),
                                                Missing.IsEmpty() ? TEXT(" none") : *Missing,
                                                Stream->GrassDepthReady()));
            return;
        }
        UE_LOG(LogTemp, Display,
               TEXT("AC2 world smoke: five native walking creature species and depth-writing grass PASS"));
        FScreenshotRequest::RequestScreenshot(
            FPaths::Combine(FPaths::ProjectSavedDir(), TEXT("Screenshots/AC2SceneryFX.png")), true, false);
        UE_LOG(
            LogTemp, Display,
            TEXT("AC2 world smoke: native HUD actions, scenery startup FX PASS (%d systems / %d particles)"),
            Effects->SourceCount(), Effects->NativeCount());
        SmokeStage = 22;
        StageTime = 0;
    }
    else if (SmokeStage == 22 && StageTime > .5f)
    {
        SmokeStart = P->GetActorLocation();
        FScreenshotRequest::RequestScreenshot(
            FPaths::Combine(FPaths::ProjectSavedDir(), TEXT("Screenshots/AC2GrassBefore.png")), true, false);
        SmokeStage = 23;
        StageTime = 0;
    }
    else if (SmokeStage == 23 && StageTime > .5f)
    {
        P->SetActorLocation(SmokeStart + FVector(2, 0, 0));
        SmokeStage = 24;
        StageTime = 0;
    }
    else if (SmokeStage == 24 && StageTime > .5f)
    {
        FScreenshotRequest::RequestScreenshot(
            FPaths::Combine(FPaths::ProjectSavedDir(), TEXT("Screenshots/AC2GrassAfter.png")), true, false);
        UE_LOG(LogTemp, Display, TEXT("AC2 grass comparison captured after a 2 cm camera translation"));
        SmokeStage = 25;
        StageTime = 0;
    }
    else if (SmokeStage == 25 && StageTime > .5f)
    {
        FVector Center = FVector::ZeroVector;
        for (const auto &Mob : Mobs)
            Center += Mob->GetActorLocation();
        Center /= Mobs.Num();
        P->SetActorLocation(Center + FVector(-1100, -1100, 650));
        PC->SetControlRotation((Center - P->GetActorLocation()).Rotation());
        SmokeStage = 26;
        StageTime = 0;
    }
    else if (SmokeStage == 26 && StageTime > 1)
    {
        FScreenshotRequest::RequestScreenshot(
            FPaths::Combine(FPaths::ProjectSavedDir(), TEXT("Screenshots/AC2Creatures.png")), true, false);
        SmokeStage = 27;
        StageTime = 0;
    }
    else if (SmokeStage == 27 && StageTime > .3f)
    {
        FScreenshotRequest::RequestScreenshot(
            FPaths::Combine(FPaths::ProjectSavedDir(), TEXT("Screenshots/AC2CreaturesMoving.png")), true,
            false);
        SmokeStage = 19;
        StageTime = 0;
    }
    else if (SmokeStage == 19 && StageTime > 2)
    {
        PreviewEffect = 0x39000000;
        CastBurst(PreviewEffect);
        SmokeStage = 20;
        StageTime = 0;
    }
    else if (SmokeStage == 20 && StageTime > .5f)
    {
        if (Effects->ActiveEmitters(PreviewEffect) < 2 || Effects->Count() > 4096)
        {
            FinishSmoke(false, TEXT("Multi-emitter preview failed"));
            return;
        }
        FScreenshotRequest::RequestScreenshot(
            FPaths::Combine(FPaths::ProjectSavedDir(), TEXT("Screenshots/AC2NativeFXUI.png")), true, false);
        UE_LOG(LogTemp, Display, TEXT("AC2 world smoke: multi-emitter preview PASS (%d active emitters)"),
               Effects->ActiveEmitters(PreviewEffect));
        SmokeStage = 21;
        StageTime = 0;
    }
    else if (SmokeStage == 21 && StageTime > 2)
    {
        if (auto *Controller = Cast<AAC2PlayerController>(PC))
            Controller->CloseUI();
        LoadBlock(InitialBlock);
        SmokeStage = 14;
        StageTime = 0;
    }
    else if (SmokeStage == 14 && Stream->AllReady() && !bWaiting && StageTime > 2)
        FinishSmoke(
            true,
            TEXT("native HUD, streamed scenery FX, multiple emitters, rain/shelter, player, NPC combat, "
                 "water, interiors, LOD, streaming and sky"));
}
void AAC2GameMode::FinishSmoke(bool Success, const FString &Message)
{
    bSmoke = false;
    UE_LOG(LogTemp, Display, TEXT("AC2 world smoke %s: %s"), Success ? TEXT("PASS") : TEXT("FAIL"), *Message);
    FString Report;
    if (FParse::Value(FCommandLine::Get(), TEXT("AC2SmokeReport="), Report))
    {
        IFileManager::Get().MakeDirectory(*FPaths::GetPath(Report), true);
        FFileHelper::SaveStringToFile(Success ? TEXT("PASS") : FString::Printf(TEXT("FAIL: %s (%s)"), *Message, *Status), *Report);
    }
    FPlatformMisc::RequestExitWithStatus(false, Success ? 0 : 1);
}
void AAC2PlayerController::AC2Block(const FString &Text)
{
    uint32 B;
    auto *M = GetWorld()->GetAuthGameMode<AAC2GameMode>();
    if (M && AC2::ParseBlock(Text, B))
        M->LoadBlock(B);
}
void AAC2PlayerController::AC2Fly()
{
    if (auto *M = GetWorld()->GetAuthGameMode<AAC2GameMode>())
        M->ToggleFlight();
}
void AAC2PlayerController::AC2Time(float Hour)
{
    if (auto *M = GetWorld()->GetAuthGameMode<AAC2GameMode>())
        M->SetHour(Hour);
}

void AAC2GameMode::LoadCell(uint32 Id)
{
    if ((Id & 65535) < 256 || !LoadBlock(Id >> 16))
        return;
    PendingCell = Id;
    if(!OfflineDeparture)Stream->SetInteriorCell(Id);
}
void AAC2GameMode::Weather(int32 Index)
{
    if (Sky)
    {
        Sky->SetWeather(Index < 0 ? Sky->WeatherIndex + 1 : Index);
        Notice = FString::Printf(TEXT("Native weather day %08X"), Sky->DayId());
    }
}
void AAC2GameMode::SpawnMob(uint32 Visual)
{
    if(Network) { Notice=TEXT("Population is controlled by the server."); return; }
    auto *PC = GetWorld()->GetFirstPlayerController();
    APawn *P = PC ? PC->GetPawn() : nullptr;
    if (!P || !Stream)
        return;
    if (Mobs.Num() >= 12)
    {
        Notice = TEXT("Test population limit reached (12)");
        return;
    }
    if (bWaiting)
        return;
    const float A = Mobs.Num() * 2.39996f;
    const FVector Preferred = P->GetActorLocation() + FVector(FMath::Cos(A), FMath::Sin(A), 0) * 600;
    if (!Visual)
        Visual = AC2CreaturePreviews[CreatureIndex++ % UE_ARRAY_COUNT(AC2CreaturePreviews)].Visual;
    FActorSpawnParameters Params;
    Params.SpawnCollisionHandlingOverride = ESpawnActorCollisionHandlingMethod::AlwaysSpawn;
    auto *Mob =
        GetWorld()->SpawnActor<AAC2Mob>(Preferred + FVector(0, 0, 1000), FRotator::ZeroRotator, Params);
    if (!Mob)
        return;
    Mob->SetActorEnableCollision(false);
    if (!Mob->Initialize(DatDirectory, Visual))
    {
        Mob->Destroy();
        Notice = TEXT("Visual could not be decoded");
        return;
    }
    FVector Pos;
    if (!Stream->SpawnPosition(Preferred, InteriorBlock, Pos,
                               Mob->GetCapsuleComponent()->GetScaledCapsuleRadius(),
                               Mob->GetCapsuleComponent()->GetScaledCapsuleHalfHeight(), Mob))
    {
        Mob->Destroy();
        Notice = TEXT("No clear floor space nearby for this creature");
        return;
    }
    Mob->PlaceAt(Pos);
    Mob->DisplayName = FString::Printf(TEXT("Test creature %08X"), Visual);
    for (const auto &Creature : AC2CreaturePreviews)
        if (Creature.Visual == Visual)
            Mob->DisplayName = FString(Creature.Name) + TEXT(" (test)");
    Mobs.Add(Mob);
    Notice = TEXT("Spawned ") + Mob->DisplayName;
    UE_LOG(LogTemp, Display, TEXT("AC2 population: %s at %s owner=%04X"), *Mob->DisplayName, *Pos.ToString(),
           InteriorBlock);
}
void AAC2GameMode::TargetNext()
{
    if(Network) { Network->TargetNext(); return; }
    if (Mobs.IsEmpty())
    {
        Target = nullptr;
        return;
    }
    int32 I = Mobs.IndexOfByPredicate([&](const auto &M) { return M.Get() == Target; });
    for (int32 N = 0; N < Mobs.Num(); ++N)
    {
        auto *M = Mobs[(I + 1 + N) % Mobs.Num()].Get();
        if (M && M->Health > 0)
        {
            Target = M;
            return;
        }
    }
    Target = nullptr;
}
void AAC2GameMode::Attack()
{
    if(Network) { Network->Attack(); return; }
    auto *PC = GetWorld()->GetFirstPlayerController();
    if (!PC || !PC->GetPawn() || AttackCooldown > 0)
        return;
    auto* Player=Cast<AAC2Explorer>(PC->GetPawn());
    if(!Player||Player->IsDead()||Player->IsHeld())return;
    if (!Target)
        TargetNext();
    if (!Target)
        return;
    if (FVector::Distance(Target->GetActorLocation(), PC->GetPawn()->GetActorLocation()) > 350)
    {
        Notice = TEXT("Move within 3.5 m of the target");
        return;
    }
    FHitResult Hit;
    FCollisionQueryParams Q;
    Q.AddIgnoredActor(PC->GetPawn());
    if (GetWorld()->LineTraceSingleByObjectType(Hit, PC->GetPawn()->GetActorLocation(),
                                                Target->GetActorLocation(),
                                                FCollisionObjectQueryParams(ECC_WorldStatic), Q))
    {
        if(bSmoke)UE_LOG(LogTemp, Display, TEXT("AC2 test obstruction: attack %s component=%s hit=%s start=%s bounds=%s"),
            *GetNameSafe(Hit.GetActor()),*GetNameSafe(Hit.GetComponent()),*Hit.ImpactPoint.ToString(),
            *PC->GetPawn()->GetActorLocation().ToString(),Hit.GetComponent()?*Hit.GetComponent()->Bounds.ToString():TEXT("none"));
        Notice = TEXT("Target is behind scenery");
        return;
    }
    const int32 Damage = Characters.Active() ? Characters.Active()->Damage(CharacterCatalog) : 25;
    if (Target->Hit(Damage))
    {
        Player->SetActorRotation(FRotator(0,(Target->GetActorLocation()-Player->GetActorLocation()).Rotation().Yaw,0));
        Player->PlayBehavior(AC2Motion::Attack,AC2Motion::Unarmed);
        AttackCooldown = .5f;
        Effects->Burst(Target->GetActorLocation(), FLinearColor(1, .55f, .1f));
        Notice = Target->Health > 0 ? FString::Printf(TEXT("Hit: %d damage (offline)"), Damage)
                                    : TEXT("Target defeated (offline)");
    }
}
void AAC2GameMode::CastBurst(uint32 Id)
{
    if(Network) { Network->StarterSkill(2); return; }
    auto *PC = GetWorld()->GetFirstPlayerController();
    if (Effects && PC && PC->GetPawn())
        Notice = Effects->NativeBurst(Id, PC->GetPawn()->GetActorLocation() +
                                              PC->GetControlRotation().Vector() * 150)
                     ? TEXT("Native particle burst preview")
                     : TEXT("Unsupported particle record");
}
void AAC2PlayerController::AC2Cell(const FString &Text)
{
    if (auto *M = GetWorld()->GetAuthGameMode<AAC2GameMode>())
    {
        FString V = Text;
        V.RemoveFromStart(TEXT("0x"));
        bool Valid = V.Len() == 8;
        for (TCHAR C : V)
            Valid &= FChar::IsHexDigit(C);
        if (Valid)
            M->LoadCell(FCString::Strtoui64(*V, nullptr, 16));
    }
}
void AAC2PlayerController::AC2Weather(int32 I)
{
    if (auto *M = GetWorld()->GetAuthGameMode<AAC2GameMode>())
        M->Weather(I);
}
void AAC2PlayerController::AC2Rain(float A)
{
    if (FMath::IsFinite(A))
        if (auto *M = GetWorld()->GetAuthGameMode<AAC2GameMode>())
            M->Rain(A);
}
void AAC2PlayerController::AC2Effect(const FString &Id)
{
    if (auto *M = GetWorld()->GetAuthGameMode<AAC2GameMode>())
        M->CastBurst(FCString::Strtoui64(*Id, nullptr, 16));
}
void AAC2PlayerController::AC2Spawn(const FString &V)
{
    if (auto *M = GetWorld()->GetAuthGameMode<AAC2GameMode>())
    {
        bool Hex = V.Len() == 8;
        for (TCHAR C : V)
            Hex &= FChar::IsHexDigit(C);
        for (const auto &Creature : AC2CreaturePreviews)
            if (V.Equals(Creature.Name, ESearchCase::IgnoreCase))
            {
                M->SpawnMob(Creature.Visual);
                return;
            }
        if (V.IsEmpty())
            M->SpawnMob();
        else if (Hex)
            M->SpawnMob(FCString::Strtoui64(*V, nullptr, 16));
        else
            M->Notice = TEXT("AC2Spawn: Drudge, Shreth, Reedshark, Beetle, Banderling or 8-digit visual ID");
    }
}
void AAC2PlayerController::AC2Recall(){if(auto* M=GetWorld()->GetAuthGameMode<AAC2GameMode>())M->Recall();}
void AAC2PlayerController::Map()
{
    if (auto *H = Cast<AAC2HUD>(GetHUD()))
        if (H->GameUI) H->GameUI->ToggleMap();
}
void AAC2PlayerController::Select()
{
    if (auto *M = GetWorld()->GetAuthGameMode<AAC2GameMode>())
        M->TargetNext();
}
void AAC2PlayerController::Attack()
{
    if (auto *M = GetWorld()->GetAuthGameMode<AAC2GameMode>())
        M->Attack();
}
void AAC2PlayerController::Burst()
{
    if (auto *M = GetWorld()->GetAuthGameMode<AAC2GameMode>())
        M->CastBurst(M->PreviewEffect);
}
void AAC2PlayerController::CombatMode()
{
    if(auto* M=GetWorld()->GetAuthGameMode<AAC2GameMode>()) M->SetCombat(false);
}
bool AAC2GameMode::InCombat() const
{
    if(Network) return Network->Combat;
    auto* PC=GetWorld()->GetFirstPlayerController();
    auto* P=PC?Cast<AAC2Explorer>(PC->GetPawn()):nullptr;
    return P && !P->IsDead() && P->GetNativeMode()!=AC2Motion::Peace;
}
void AAC2GameMode::SetCombat(bool Enabled)
{
    if(!InWorld())return;
    if(Network){Network->SetCombat(Enabled);return;}
    auto* PC=GetWorld()->GetFirstPlayerController();
    if(auto* P=PC?Cast<AAC2Explorer>(PC->GetPawn()):nullptr; P && !P->IsDead())
    {
        P->StopBehavior();
        P->SetNativeMode(Enabled?AC2Motion::Unarmed:AC2Motion::Peace);
    }
}
void AAC2PlayerController::SelectUnderCursor()
{
    auto* M=GetWorld()->GetAuthGameMode<AAC2GameMode>();
    if(!M || !M->InWorld())return;
    if(!bShowMouseCursor)
    {if(auto* H=Cast<AAC2HUD>(GetHUD());H && H->GameUI)H->GameUI->ClickWorldCenter(EKeys::LeftMouseButton);return;}
    FVector Origin, Direction;
    if(M->Network && DeprojectMousePositionToWorld(Origin,Direction))
        M->Network->SelectWorldRay(Origin,Direction);
}
void AAC2PlayerController::InspectUnderCursor()
{
    if(bShowMouseCursor)return; // Visible-pointer events belong to the Slate panel under it.
    if(auto* H=Cast<AAC2HUD>(GetHUD());H && H->GameUI)H->GameUI->ClickWorldCenter(EKeys::RightMouseButton);
}
void AAC2PlayerController::UseUnderCursor()
{
    if(bShowMouseCursor)return;
    if(auto* H=Cast<AAC2HUD>(GetHUD());H && H->GameUI)H->GameUI->ClickWorldCenter(EKeys::LeftMouseButton,true);
}
void AAC2PlayerController::UseTarget()
{
    if(auto* M=GetWorld()->GetAuthGameMode<AAC2GameMode>()) if(M->Network) M->Network->UseTarget();
}
void AAC2PlayerController::MissileSkill()
{
    if(auto* M=GetWorld()->GetAuthGameMode<AAC2GameMode>()) { if(M->Network) M->Network->StarterSkill(1); }
}
void AAC2PlayerController::SetupInputComponent()
{
    Super::SetupInputComponent();
    if (BoundKeyComponent.Get() != InputComponent)
    {
        BoundKeyComponent = InputComponent;
        InputComponent->BindKey(EKeys::LeftMouseButton, IE_Pressed, this, &AAC2PlayerController::SelectUnderCursor);
        InputComponent->BindKey(EKeys::LeftMouseButton, IE_DoubleClick, this, &AAC2PlayerController::UseUnderCursor);
        InputComponent->BindKey(EKeys::RightMouseButton, IE_Pressed, this, &AAC2PlayerController::InspectUnderCursor);
        FirstGameplayKey = InputComponent->KeyBindings.Num();
        NumGameplayKeys = 0;
    }
    TArray<FAC2ShortcutKey> ShortcutKeys;FString KeyError;
    const auto* Game=GetWorld()->GetAuthGameMode<AAC2GameMode>();
    if(!FAC2ShortcutKeys::Load(AC2::ResolveDatDirectory(Game?Game->DatDirectory:TEXT("")),ShortcutKeys,KeyError))
        UE_LOG(LogTemp,Warning,TEXT("Native shortcut keys: %s"),*KeyError);
    FAC2KeyBindings Configured;
    Configured.Initialize(ShortcutKeys);
    Configured.Load(GGameUserSettingsIni);
    ApplyGameplayKeys(Configured);
}

void AAC2PlayerController::FlushPressedKeys()
{
    Super::FlushPressedKeys();
    if (auto* P=Cast<AAC2Explorer>(GetPawn()))
    {
        P->StopAutoRun();
        P->SetRunning(true);
    }
}
void AAC2PlayerController::SetCursor(bool Enabled)
{
    const bool Changed=bShowMouseCursor!=Enabled;
    if(Changed)RotationInput=FRotator::ZeroRotator;
    if(Changed && !Enabled)
    {float X=0,Y=0;if(GetMousePosition(X,Y))SavedPointer=FIntPoint(FMath::RoundToInt(X),FMath::RoundToInt(Y));}
    bShowMouseCursor = Enabled;
    bEnableClickEvents = Enabled;
    bEnableMouseOverEvents = Enabled;
    ResetIgnoreLookInput();
    SetIgnoreLookInput(Enabled);
    if (Enabled)
    {
        FInputModeGameAndUI Mode;
        Mode.SetHideCursorDuringCapture(false);
        Mode.SetLockMouseToViewportBehavior(EMouseLockMode::DoNotLock);
        SetInputMode(Mode);
        if(Changed && SavedPointer.IsSet())SetMouseLocation(SavedPointer->X,SavedPointer->Y);
    }
    else
        SetInputMode(FInputModeGameOnly());
}
void AAC2PlayerController::Cursor()
{
    auto* M=GetWorld()->GetAuthGameMode<AAC2GameMode>();
    auto* H=Cast<AAC2HUD>(GetHUD());
    if(!M || !M->InWorld() || (H && ((H->CharacterUI && H->CharacterUI->IsOpen()) ||
        (H->GameUI && H->GameUI->ChatActive()))))return;
    RestoreCursor(); // Pointer mode is persistent; only held-button gestures capture it.
}
void AAC2PlayerController::CloseUI()
{
    if(auto* P=Cast<AAC2Explorer>(GetPawn())) P->StopAutoRun();
    if (auto *H = Cast<AAC2HUD>(GetHUD()))
        if (H->GameUI && H->GameUI->ChatActive())
        {
            H->GameUI->EndChat();
            return;
        }
    if (auto *H = Cast<AAC2HUD>(GetHUD()))
        if (H->GameUI && H->GameUI->ClosePanels(true))
            return;
    if (auto *H = Cast<AAC2HUD>(GetHUD()))
        if (H->CharacterUI && H->CharacterUI->IsOpen())
        {
            H->CharacterUI->Close();
            return;
        }
    if (auto *M = GetWorld()->GetAuthGameMode<AAC2GameMode>())
        M->bMap = false;
    if(auto* H=Cast<AAC2HUD>(GetHUD()))if(H->GameUI)H->GameUI->ToggleOptions();
}
void AAC2PlayerController::Chat()
{
    if (auto *H = Cast<AAC2HUD>(GetHUD()))
        if (H->GameUI)
            H->GameUI->BeginChat();
}
void AAC2PlayerController::Inventory()
{
    if (auto *H = Cast<AAC2HUD>(GetHUD()))
    {
        H->InitializeCharacterUI();
        if (H->GameUI)
            H->GameUI->ToggleInventory();
    }
}
void AAC2PlayerController::CharacterStats()
{
    if (auto *H = Cast<AAC2HUD>(GetHUD()))
    {
        H->InitializeCharacterUI();
        if (H->GameUI)
            H->GameUI->ToggleStats();
    }
}
void AAC2PlayerController::CharacterSelect()
{
    auto* Mode = GetWorld()->GetAuthGameMode<AAC2GameMode>();
    if (!Mode) return;
    if (Mode->Network && Mode->Network->IsWorld())
        Mode->Network->Logout();
}
void AAC2GameMode::UIAction(FName Action)
{
    if(Action==TEXT("Recall")){Recall();return;}
    if (Action == TEXT("Strike"))
        Attack();
    else if (Action == TEXT("Target"))
        TargetNext();
    else if (Action == TEXT("Cast"))
        CastBurst(PreviewEffect);
    else if (Action == TEXT("Inventory") || Action == TEXT("Stats") || Action == TEXT("Characters"))
    {
        if (auto *PC = Cast<AAC2PlayerController>(GetWorld()->GetFirstPlayerController()))
        {
            if (Action == TEXT("Inventory"))
                PC->Inventory();
            else if (Action == TEXT("Stats"))
                PC->CharacterStats();
            else
                PC->CharacterSelect();
        }
    }
    else if (Action == TEXT("Map"))
    {
        if (auto *PC = Cast<AAC2PlayerController>(GetWorld()->GetFirstPlayerController())) PC->Map();
    }
}
