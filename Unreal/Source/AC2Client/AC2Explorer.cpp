#include "AC2Explorer.h"
#include "AC2CharacterMovement.h"
#include "AC2Locomotion.h"
#include "AC2GameMode.h"
#include "AC2PortalSpace.h"
#include "Camera/CameraComponent.h"
#include "Components/CapsuleComponent.h"
#include "Components/InputComponent.h"
#include "GameFramework/CharacterMovementComponent.h"
#include "GameFramework/PlayerInput.h"
#include "Engine/World.h"
#include "GameFramework/SpringArmComponent.h"
#include "ProceduralMeshComponent.h"

AAC2Explorer::AAC2Explorer(const FObjectInitializer& ObjectInitializer)
    :Super(ObjectInitializer.SetDefaultSubobjectClass<UAC2CharacterMovement>(ACharacter::CharacterMovementComponentName))
{
    PrimaryActorTick.bCanEverTick = true;
    GetCapsuleComponent()->InitCapsuleSize(34, 103);
    Camera = CreateDefaultSubobject<UCameraComponent>(TEXT("View"));
    Camera->PostProcessSettings.bOverride_MotionBlurAmount = true;
    Camera->PostProcessSettings.MotionBlurAmount = 0;
    Boom = CreateDefaultSubobject<USpringArmComponent>(TEXT("CameraBoom"));
    Boom->SetupAttachment(GetCapsuleComponent());
    Boom->SetRelativeLocation(FVector(0, 0, 78));
    Boom->TargetArmLength = 380;
    Boom->bUsePawnControlRotation = true;
    Camera->SetupAttachment(Boom);
    Body = CreateDefaultSubobject<USceneComponent>(TEXT("NativeBody"));
    Body->SetupAttachment(GetCapsuleComponent());
    Body->SetRelativeLocation(FVector(0, 0, -103));
    Body->SetRelativeRotation(FRotator(0, -90, 0));
    bUseControllerRotationYaw = false;
    auto *M = GetCharacterMovement();
    M->MaxStepHeight = 60;
    M->SetWalkableFloorAngle(55);
    M->JumpZVelocity = 500;
    M->GravityScale = 1.4f;
    M->BrakingDecelerationFlying = 12000;
    M->MaxAcceleration = 18000;
    M->bOrientRotationToMovement = false;
    M->bUseControllerDesiredRotation = false;
    M->RotationRate = FRotator(0, 540, 0);
    UpdateSpeed();
}
void AAC2Explorer::CalcCamera(float DeltaTime,FMinimalViewInfo& OutResult)
{
    Super::CalcCamera(DeltaTime,OutResult);
    // The HMD already supplied a tracked pose. Do not shake or orbit the viewer.
    if (VRPresentation) return;
    OutResult.Location+=CameraEffects.Offset;
    if (ShardCameraSockets)
    {
        FVector Eye, Focus;
        if (GetWorld()->GetTimeSeconds() >= ShardCameraUntil)
            ShardCameraSockets = nullptr;
        else if (ShardCameraSockets(Eye, Focus) && !Eye.Equals(Focus))
        {
            OutResult.Location = Eye;
            OutResult.Rotation = (Focus - Eye).Rotation();
        }
    }
    auto* PC=Cast<APlayerController>(GetController());
    auto* HUD=PC?Cast<AAC2HUD>(PC->GetHUD()):nullptr;
    if (HUD && HUD->PortalEffect)
    {
        const float Scale=HUD->PortalEffect->WorldFOVScale();
        if(Scale!=1.f) OutResult.FOV=FMath::Clamp(OutResult.FOV*Scale,5.f,170.f);
    }
}
void AAC2Explorer::SetupPlayerInputComponent(UInputComponent *Input)
{
    Super::SetupPlayerInputComponent(Input);
    static bool AddedMouseAxes = false;
    if (!AddedMouseAxes)
    {
        AddedMouseAxes = true;
        UPlayerInput::AddEngineDefinedAxisMapping(FInputAxisKeyMapping(TEXT("AC2Turn"), EKeys::MouseX, 1));
        UPlayerInput::AddEngineDefinedAxisMapping(FInputAxisKeyMapping(TEXT("AC2Look"), EKeys::MouseY, -1));
    }
    Input->BindAxis(TEXT("AC2Forward"), this, &AAC2Explorer::Forward);
    Input->BindAxis(TEXT("AC2Right"), this, &AAC2Explorer::Right);
    Input->BindAxis(TEXT("AC2Up"), this, &AAC2Explorer::Up);
    Input->BindAxis(TEXT("AC2Turn"), this, &AAC2Explorer::Turn);
    Input->BindAxis(TEXT("AC2Look"), this, &AAC2Explorer::Look);
    Input->BindAxis(TEXT("AC2KeyboardTurn"), this, &AAC2Explorer::KeyboardTurn);
}
void AAC2Explorer::Forward(float V)
{
    const auto* PC=Cast<AAC2PlayerController>(Controller);
    if (!FMath::IsNearlyZero(V) || bHeld || !PC || PC->IsMoveInputIgnored()) StopAutoRun();
    if (bAutoRun || (PC && PC->MouseForward)) V=1;
    ManualAxes.X=V;
    GetCharacterMovement()->bUseControllerDesiredRotation=PC && PC->CameraSteersPlayer;
    if (!bHeld && Controller)
    {
        const double Yaw = PC && PC->CameraSteersPlayer ? GetControlRotation().Yaw : GetActorRotation().Yaw;
        const FRotator R(bFly ? GetControlRotation().Pitch : 0, Yaw, 0);
        AddMovementInput(R.Vector(), V);
    }
}
void AAC2Explorer::Right(float V)
{
    ManualAxes.Y=V;
    const auto* PC=Cast<AAC2PlayerController>(Controller);
    if (!bHeld && Controller)
    {
        const double Yaw = PC && PC->CameraSteersPlayer ? GetControlRotation().Yaw : GetActorRotation().Yaw;
        AddMovementInput(FRotationMatrix(FRotator(0,Yaw,0)).GetUnitAxis(EAxis::Y),V);
    }
}
void AAC2Explorer::Up(float V)
{
    ManualAxes.Z=(bFly || bSwim)?V:0;
    if (!bHeld && (bFly || bSwim))
        AddMovementInput(FVector::UpVector, V);
}
void AAC2Explorer::Turn(float V)
{
    ManualMouseTurn=V;
    AddControllerYawInput(V*MouseSensitivity);
}
void AAC2Explorer::Look(float V)
{
    AddControllerPitchInput(V*MouseSensitivity*(InvertMouse?-1:1));
}
void AAC2Explorer::KeyboardTurn(float V)
{
    ManualKeyboardTurn=V;
    if(bHeld || bDead || FMath::IsNearlyZero(V) || !Controller || Controller->IsMoveInputIgnored())return;
    const auto* PC=Cast<AAC2PlayerController>(Controller);
    const FRotator TurnDelta(0,V*GetCharacterMovement()->RotationRate.Yaw*GetWorld()->GetDeltaSeconds(),0);
    if (!PC || !PC->CameraSteersPlayer)
        AddActorWorldRotation(TurnDelta);
    if (!PC || !PC->FreeOrbit)
        Controller->SetControlRotation(Controller->GetControlRotation()+TurnDelta);
}
bool AAC2Explorer::HasManualMovementInput() const
{
    if (VRMoving) return true;
    const auto* PC=Cast<AAC2PlayerController>(Controller);
    return PC && !bHeld && !bDead && !PC->IsMoveInputIgnored() &&
        (!ManualAxes.IsNearlyZero() || !FMath::IsNearlyZero(ManualKeyboardTurn) || bPressedJump ||
         (PC->CameraSteersPlayer && !FMath::IsNearlyZero(ManualMouseTurn)));
}
void AAC2Explorer::UpdateWalkModifier()
{
    const auto* PC = Cast<AAC2PlayerController>(Controller);
    SetRunning(!PC || !PC->WalkKeyDown());
}
void AAC2Explorer::ToggleAutoRun()
{
    const auto* PC=Cast<APlayerController>(Controller);
    const auto* Mode=GetWorld()->GetAuthGameMode<AAC2GameMode>();
    if (PC && Mode && Mode->InWorld() && !bHeld && !bDead && !PC->IsMoveInputIgnored())
        bAutoRun=!bAutoRun;
}
void AAC2Explorer::StartJump()
{
    if (!bHeld && !bDead && !bFly)
    {
        if (bSwim)
        {bSwimUp=true;AddMovementInput(FVector::UpVector, 1);}
        else if(!PendingJump && !ImmediateJump && GroundTime>=.5f && GetCharacterMovement()->IsMovingOnGround())
        {
            if(PlayBehavior(AC2Motion::Jump) && Model->JumpDelay()>0)
                PendingJump=Model->BehaviorInstance(AC2Motion::Jump);
            else ImmediateJump=true;
            GroundTime=0;
        }
    }
}
void AAC2Explorer::EndJump(){bSwimUp=false;StopJumping();}
void AAC2Explorer::UpdateSpeed()
{
    auto* M=Cast<UAC2CharacterMovement>(GetCharacterMovement());
    const uint32 Element=bSwim?AC2Motion::Water:bWade?AC2Motion::SeaFloor:M->IsFalling()?AC2Motion::Air:AC2Motion::Ground;
    const auto* Game=GetWorld()?GetWorld()->GetAuthGameMode<AAC2GameMode>():nullptr;
    const auto* Floor=M->CurrentFloor.HitResult.GetComponent();
    const bool OnLandscape=M->IsMovingOnGround() && Floor && Floor->ComponentHasTag(TEXT("AC2TerrainSurface"));
    const FVector Feet=GetActorLocation()-FVector(0,0,GetCapsuleComponent()->GetScaledCapsuleHalfHeight());
    const uint32 Terrain=Game && !bFly ? Game->MotionTerrain(Feet,OnLandscape) : 0x80000001;
    if(Model)Model->SetMotionTerrain(Terrain);
    const uint32 Modifier=TerrainModifiers.FindRef(Terrain);
    auto Values=Model?Model->MotionData().Values(Element,AC2Locomotion::AnimationMode(Element,NativeMode),Terrain,GlobalModifier,Modifier):FAC2MotionValues();
    auto Ground=Model?Model->MotionData().Values(bWade?AC2Motion::SeaFloor:AC2Motion::Ground,NativeMode,Terrain,GlobalModifier,Modifier):FAC2MotionValues();
    for(auto* V:{&Values,&Ground})
    {
        if(HoverOverride>=0)V->Hover=HoverOverride;
        V->Forward*=VelocityScale;V->Backward*=VelocityScale;V->Strafe*=VelocityScale;V->Vertical*=VelocityScale;
        V->ForwardAccel*=AccelerationScale;V->BackwardAccel*=AccelerationScale;V->StrafeAccel*=AccelerationScale;V->VerticalAccel*=AccelerationScale;
        V->Jump*=JumpScale;
    }
    // The capsule and the coordinates reported to the server remain at the feet.
    if(bModel)
    {
        const double Height=BodyBaseZ+(M->IsMovingOnGround()?Ground.Hover*100.:0.);
        if(!FMath::IsNearlyEqual(Body->GetRelativeLocation().Z,Height))
            Body->SetRelativeLocation(FVector(0,0,Height));
    }
    M->Native=Values;
    M->GroundNative=Ground;
    M->Pace=bFast?1.f:.55f;
    M->MaxWalkSpeed=Ground.Forward*100*(bFast?1.f:.55f);
    M->MaxCustomMovementSpeed=Values.Forward*100;
    M->MaxFlySpeed=bFast?12000:4000;
    M->MaxAcceleration=bFly?18000:FMath::Max(Values.ForwardAccel,Values.StrafeAccel)*100;
    M->BrakingDecelerationWalking=Ground.ForwardBrake*100;
    M->GroundFriction=0;
    M->AirControl=Values.ForwardAccel>0 ? FMath::Clamp(Values.ForwardAccel/FMath::Max(1.f,Ground.ForwardAccel),0.f,1.f):0;
    M->GravityScale=1;
    M->JumpZVelocity=Ground.Jump*100*FMath::Max(.5,Body->GetRelativeScale3D().Z);
    M->RotationRate.Yaw=GetVelocity().Size2D()>100?Ground.RunTurn:Ground.StillTurn;
}
bool AAC2Explorer::IsFlying() const
{
    return bFly;
}
void AAC2Explorer::SetFlying(bool Flying)
{
    bFly = Flying;
    UpdateSpeed();
    if (!bHeld)
        GetCharacterMovement()->SetMovementMode(Flying?MOVE_Flying:bSwim?MOVE_Custom:MOVE_Walking,bSwim?1:0);
}
void AAC2Explorer::SetServerMovementLocked(bool Locked)
{
    if (bServerMovementLocked == Locked) return;
    bServerMovementLocked = Locked;
    SetHeld(bLocalHold);
}
void AAC2Explorer::SetHeld(bool Held)
{
    bLocalHold = Held;
    bHeld = bLocalHold || bServerMovementLocked || bDead;
    if (bHeld)
    {
        PendingJump=0;ImmediateJump=false;
        StopAutoRun();
        EndJump();
        GetCharacterMovement()->StopMovementImmediately();
        GetCharacterMovement()->DisableMovement();
    }
    else
        GetCharacterMovement()->SetMovementMode(bFly?MOVE_Flying:bSwim?MOVE_Custom:MOVE_Walking,bSwim?1:0);
}
void AAC2Explorer::ToggleFly()
{
    if (auto *Mode = GetWorld()->GetAuthGameMode<AAC2GameMode>())
        Mode->ToggleFlight();
}

void AAC2Explorer::BeginPlay()
{
    Super::BeginPlay();
    SetActorHiddenInGame(true);
    SetHeld(true);
}
bool AAC2Explorer::ApplyAvatar(uint32 Physics, float Height, float Build, const FAC2Appearance &Appearance)
{
    auto *Mode = GetWorld()->GetAuthGameMode<AAC2GameMode>();
    if (!Mode)
        return false;
    Model.Reset();
    for (auto &C : ModelComponents)
        if (C.IsValid())
            C->DestroyComponent();
    ModelComponents.Reset();
    Body->SetRelativeScale3D(FVector::OneVector);
    TInlineComponentArray<UActorComponent *> Before(this);
    FString Error;
    Model = MakeUnique<FAC2AssetLibrary>();
    bModel = Model->Open(AC2::ResolveDatDirectory(Mode->DatDirectory), Error) &&
             Model->DrawModel(Physics, this, Body, Appearance);
    if(MotionDescriptor)Model->SetMotionDescriptor(MotionDescriptor);
    Model->SetHealth(AppearanceHealth,AppearanceMaxHealth);
    TInlineComponentArray<UActorComponent *> After(this);
    for (auto *C : After)
        if (!Before.Contains(C))
            ModelComponents.Add(C);
    const FBox Bounds = Model->ModelBounds();
    const FBox Feet = Model->ModelBounds(0x81000001);
    const float FootZ = Feet.IsValid ? Feet.Min.Z : Bounds.Min.Z;
    if (Bounds.IsValid)
    {
        const float OldHalf = GetCapsuleComponent()->GetUnscaledCapsuleHalfHeight();
        const float Radius =
            FMath::Clamp(float(FMath::Min(Bounds.GetSize().X, Bounds.GetSize().Y) * Build * .3), 24.f, 70.f);
        const float Half = FMath::Max(Radius, float((Bounds.Max.Z - FootZ) * Height * .5));
        GetCapsuleComponent()->SetCapsuleSize(Radius, Half);
        AddActorWorldOffset(FVector(0, 0, Half - OldHalf), false, nullptr, ETeleportType::TeleportPhysics);
        Body->SetRelativeScale3D(FVector(Build, Build, Height));
        BodyBaseZ = -Half - FootZ * Height;
        Body->SetRelativeLocation(FVector(0, 0, BodyBaseZ));
        Boom->SetRelativeLocation(FVector(0, 0, Half * .75));
    }
    if(VRPresentation && !bThirdPerson)Body->SetVisibility(false,true);
    UE_LOG(LogTemp, Display, TEXT("AC2 player native model: %s %s"), bModel ? TEXT("loaded") : TEXT("failed"),
           *Error);
    return bModel;
}
void AAC2Explorer::EndPlay(const EEndPlayReason::Type Reason)
{
    CancelShardPresentation();
    Model.Reset();
    Super::EndPlay(Reason);
}
void AAC2Explorer::Tick(float Delta)
{
    Super::Tick(Delta);
    CameraEffects.Advance(Delta,GetActorLocation());
    AnimationTime += Delta;
    GroundTime=GetCharacterMovement()->IsMovingOnGround()?GroundTime+Delta:0;
    UpdateSpeed();
    auto JumpImpulse=[&](){
        if(!bHeld && !bDead && !bSwim && !bFly && GetCharacterMovement()->IsMovingOnGround())
            LaunchCharacter(FVector(0,0,GetCharacterMovement()->JumpZVelocity),false,true);
    };
    if(ImmediateJump){ImmediateJump=false;JumpImpulse();}
    if (Model && bModel)
    {
        if(auto* Mode=GetWorld()->GetAuthGameMode<AAC2GameMode>();Mode && !Mode->Network)
            if(auto* Profile=Mode->Characters.Active())SetHealth(Profile->Health,100);
        // CMotionInterp::UpdateMovement: long fall and near-ground preparation,
        // driven by walkable distance, not by a hard-coded animation timer.
        if(!bSwim && !bHeld && GetCharacterMovement()->IsFalling() && GetVelocity().Z < -200)
        {
            FHitResult Floor;FCollisionQueryParams Query(SCENE_QUERY_STAT(AC2FallPose),true,this);
            const FVector Feet=GetActorLocation()-FVector(0,0,GetCapsuleComponent()->GetScaledCapsuleHalfHeight());
            const bool Found=GetWorld()->LineTraceSingleByChannel(Floor,Feet,Feet-FVector(0,0,10000),ECC_Visibility,Query);
            const float Height=Found&&Floor.ImpactNormal.Z>.57f?(Feet-Floor.ImpactPoint).Z:10000;
            if(Height<130 && !Model->BehaviorDuration(AC2Motion::Land)){StopBehavior(AC2Motion::Fall);PlayBehavior(AC2Motion::Land);}
            else if((Height>5000 || (Height>1000 && GetVelocity().Z<-1900)) && !Model->BehaviorDuration(AC2Motion::Fall))PlayBehavior(AC2Motion::Fall,0,1,true);
        }
        const FVector LocalVelocity =
            Body->GetComponentTransform().InverseTransformVector(GetVelocity());
        const uint32 Element=bSwim?AC2Motion::Water:bWade?AC2Motion::SeaFloor:GetCharacterMovement()->IsFalling()?AC2Motion::Air:AC2Motion::Ground;
        Model->SetAnimationState(Element,AC2Locomotion::AnimationMode(Element,bDead?AC2Motion::Dead:NativeMode));
        const auto* Movement=GetCharacterMovement();
        FVector AnimationLook=FVector::ZeroVector;
        if(auto* Mode=GetWorld()->GetAuthGameMode<AAC2GameMode>();Mode && Mode->Network && !bDead)
        {
            AnimationLook=Mode->Network->PlayerLook(Delta);
            Mode->Network->ReportPlayerLook(AnimationLook);
        }
        Model->SetAnimationEnvironment(Movement->IsMovingOnGround(),
            Body->GetComponentTransform().InverseTransformVectorNoScale(Movement->CurrentFloor.HitResult.ImpactNormal),AnimationLook);
        Model->Animate(AnimationTime, GetVelocity().Size2D(), &LocalVelocity);
        // Only the local movement owner consumes animation impulses. Remote
        // snapshots, previews and equipment must not move the character.
        Model->ConsumeAnimationImpulses([&](uint64 Instance,bool IsJump,const FVector& Velocity){
            if(IsJump)
            {
                if(PendingJump && PendingJump==Instance){PendingJump=0;JumpImpulse();}
            }
            else if(!bHeld && !bDead && !bSwim && !bFly)
            {
                const auto* Game=GetWorld()->GetAuthGameMode<AAC2GameMode>();
                const uint32 Terrain=Game?Game->MotionTerrain(GetActorLocation(),false):0x80000001;
                const auto Air=Model->MotionData().Values(AC2Motion::Air,
                    AC2Locomotion::AnimationMode(AC2Motion::Air,NativeMode),Terrain,
                    GlobalModifier,TerrainModifiers.FindRef(Terrain));
                CastChecked<UAC2CharacterMovement>(GetCharacterMovement())->ApplyAnimationImpulse(Velocity,Air);
            }
        });
    }
    if(PendingJump && (!Model || Model->BehaviorInstance(AC2Motion::Jump)!=PendingJump))PendingJump=0;
    if (bSwim && !bFly && !bHeld)
    {
        if(bSwimUp)AddMovementInput(FVector::UpVector,1);
        auto* M=Cast<UAC2CharacterMovement>(GetCharacterMovement());
        M->WaterLevel=WaterLevel;
        M->WaterDepthOffset=GetCapsuleComponent()->GetScaledCapsuleHalfHeight()*(2*(Model?Model->MotionData().Water:.75f)-1);
    }
}
void AAC2Explorer::ToggleView()
{
    bThirdPerson = !bThirdPerson;
    Boom->TargetArmLength = bThirdPerson ? ThirdPersonDistance : 0;
    Body->SetVisibility(bThirdPerson, true);
}
void AAC2Explorer::ZoomCamera(float Delta)
{
    if(!FMath::IsFinite(Delta) || FMath::IsNearlyZero(Delta))return;
    // CameraManager zoom uses a bounded distance. Tab restores the saved shoulder distance.
    float Distance=bThirdPerson?ThirdPersonDistance:Delta<0?50:0;
    Distance=FMath::Clamp(Distance-Delta*50.f,0.f,1000.f);
    bThirdPerson=Distance>=100;
    if(bThirdPerson)ThirdPersonDistance=Distance;
    Boom->TargetArmLength=bThirdPerson?Distance:0;
    Body->SetVisibility(bThirdPerson,true);
}
void AAC2Explorer::SetCameraDistance(float Distance)
{
    ThirdPersonDistance=FMath::Clamp(Distance,100.f,1000.f);
    if(bThirdPerson)Boom->TargetArmLength=ThirdPersonDistance;
}
void AAC2Explorer::SetWater(bool InWater, double Level)
{
    WaterLevel = Level;
    if (bSwim == InWater)
        return;
    bSwim = InWater;
    if (!bHeld)
        GetCharacterMovement()->SetMovementMode(bFly?MOVE_Flying:bSwim?MOVE_Custom:MOVE_Walking,bSwim?1:0);
    UpdateSpeed();
}
void AAC2Explorer::UpdateWater(bool Present,double Level)
{
    const float Height=GetCapsuleComponent()->GetScaledCapsuleHalfHeight()*2;
    const double Depth=Level-(GetActorLocation().Z-Height*.5);
    const float WaterThreshold=Model?Model->MotionData().Water:.75f;
    const float WadeThreshold=Model?Model->MotionData().SeaFloor:.1f;
    bWade=Present && Depth>Height*WadeThreshold && Depth<Height*WaterThreshold && GetCharacterMovement()->IsMovingOnGround();
    // Small hysteresis keeps wave/sweep roundoff from alternating ground and swim each tick.
    SetWater(Present && Depth>Height*WaterThreshold-(bSwim?30:0),Level);
}
bool AAC2Explorer::PlayBehavior(uint32 Behavior,uint32 Mode,float Rate,bool Hold,uint32 Effect,uint32 Script,const FAC2BehaviorTarget& TargetInfo)
{
    // BehaviorParams.mode chooses this clip. DoMode/SetMode own the persistent stance.
    const uint32 ClipMode=Mode?Mode:NativeMode;
    if(bSwim && Behavior!=AC2Motion::Death && Behavior!=AC2Motion::Hit)return false;
    return Model && Model->PlayBehavior(Behavior,AC2Locomotion::AnimationMode(bSwim?AC2Motion::Water:AC2Motion::Ground,ClipMode),Rate,Hold,Effect,Script,TargetInfo);
}
void AAC2Explorer::StopBehavior(uint32 Behavior){if(Model)Model->StopBehavior(Behavior);}
void AAC2Explorer::ReleaseBehavior(uint32 Behavior){if(Model)Model->ReleaseBehavior(Behavior);}
void AAC2Explorer::StopAnimationLayer(uint32 Layer){if(Model)Model->StopAnimationLayer(Layer);}
bool AAC2Explorer::PlayPickup()
{
    // The inventory reach is authored in peace mode. Resolve that clip without
    // changing the server-owned stance or the locomotion mode on completion.
    return !bDead && !bSwim && Model && Model->PlayBehavior(AC2Motion::Pickup,AC2Motion::Peace);
}
uint64 AAC2Explorer::BehaviorInstance(uint32 Behavior) const{return Model?Model->BehaviorInstance(Behavior):0;}
bool AAC2Explorer::CompletedHoldCycles(uint32 Behavior,uint32 Cycles) const{return Model && Model->CompletedHoldCycles(Behavior,Cycles);}
void AAC2Explorer::SetNativeMode(uint32 Mode){NativeMode=Mode;}
void AAC2Explorer::ResetMotionParameters()
{
    GlobalModifier=MotionDescriptor=0;VelocityScale=AccelerationScale=JumpScale=1;
    CameraEffects.Reset();
    TerrainModifiers.Reset();HoverOverride=-1;
    SetNetworkSliders(nullptr);
}
void AAC2Explorer::SetNetworkSliders(TSharedPtr<const FAC2NetworkSliders> Sliders)
{
    if(Model)Model->SetNetworkSliders(MoveTemp(Sliders));
}
void AAC2Explorer::SetMotionParameter(const FString& Parameter,double Value,uint32 Terrain)
{
    if(!FMath::IsFinite(Value)||Value>MAX_uint32)return;
    if(Parameter==TEXT("hover") && (Value==-1 || Value>=0))HoverOverride=float(Value);
    else if(Value<0)return;
    else if(Parameter==TEXT("terrain"))TerrainModifiers.Add(Terrain,uint32(Value));
    else if(Parameter==TEXT("clear_terrain"))TerrainModifiers.Reset();
    else if(Parameter==TEXT("descriptor")){if(Model&&Model->SetMotionDescriptor(uint32(Value)))MotionDescriptor=uint32(Value);}
    else if(Parameter==TEXT("modifier"))GlobalModifier=uint32(Value);
    else if(Parameter==TEXT("velocity"))VelocityScale=FMath::Clamp(float(Value),0.f,16.f);
    else if(Parameter==TEXT("acceleration"))AccelerationScale=FMath::Clamp(float(Value),0.f,16.f);
    else if(Parameter==TEXT("jump"))JumpScale=FMath::Clamp(float(Value),0.f,16.f);
    UpdateSpeed();
}
void AAC2Explorer::SetDead(bool Dead)
{
    if(bDead==Dead)return;
    bDead=Dead;
    if(Dead)PlayBehavior(AC2Motion::Death,AC2Motion::Dead,1,true);
    else {StopBehavior();NativeMode=AC2Motion::Peace;}
    SetHeld(bLocalHold);
}
void AAC2Explorer::Landed(const FHitResult& Hit)
{
    if(Model)Model->PlayEffect(0x40000002,FMath::Clamp(float(FMath::Abs(GetVelocity().Z)/650),.2f,1.f));
    StopBehavior(AC2Motion::Fall);
    Super::Landed(Hit);GroundTime=0;
    if(!Model || !Model->BehaviorDuration(AC2Motion::Land))PlayBehavior(AC2Motion::Land);
}
void AAC2Explorer::Hit(float Damage)
{
    auto* Mode=GetWorld()->GetAuthGameMode<AAC2GameMode>();
    if(!Mode||Mode->Network||bDead)return;
    if(auto* Profile=Mode->Characters.Active())
    {
        Profile->Health=FMath::Max(0.f,Profile->Health-Damage);
        SetHealth(Profile->Health,100);
        if(Profile->Health<=0)SetDead(true);
        else PlayBehavior(AC2Motion::Hit);
        Mode->Notice=bDead?TEXT("You have fallen. Recall to return to safety."):FString::Printf(TEXT("Hit for %.0f damage"),Damage);
    }
}
