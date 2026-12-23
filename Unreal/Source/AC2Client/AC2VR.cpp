#include "AC2VR.h"
#include "AC2VRPanel.h"
#include "AC2GameMode.h"
#include "AC2Explorer.h"
#include "AC2CharacterUI.h"
#include "AC2GameUI.h"
#include "Camera/CameraComponent.h"
#include "Components/LineBatchComponent.h"
#include "Engine/GameViewportClient.h"
#include "Engine/TextureRenderTarget2D.h"
#include "Engine/World.h"
#include "Framework/Application/SlateApplication.h"
#include "Framework/Application/SlateUser.h"
#include "GameFramework/SpringArmComponent.h"
#include "HeadMountedDisplayFunctionLibrary.h"
#include "Input/HittestGrid.h"
#include "Slate/WidgetRenderer.h"
#include "Widgets/Images/SImage.h"
#include "Widgets/Layout/SScaleBox.h"
#include "Widgets/SOverlay.h"
#include "Widgets/SVirtualWindow.h"

using namespace AC2VR;
using XR=UHeadMountedDisplayFunctionLibrary;

UAC2VRLayer::UAC2VRLayer()
{
    StereoLayerType=SLT_TrackerLocked;
    bLiveTexture=true;
    bSupportsDepth=false;
    bNoAlphaChannel=false;
}

TSharedPtr<FAC2VR> FAC2VR::Start(AAC2HUD* Owner)
{
    const bool Sim=FParse::Param(FCommandLine::Get(),TEXT("AC2VRPreview"));
    if(!Sim && (!FParse::Param(FCommandLine::Get(),TEXT("vr")) ||
       FParse::Param(FCommandLine::Get(),TEXT("nohmd"))))return {};
    auto* Controller=Cast<AAC2PlayerController>(Owner->GetOwningPlayerController());
    if(!Controller || !Controller->IsLocalPlayerController() || !FApp::CanEverRender())return {};
    if(!Sim && !XR::IsHeadMountedDisplayEnabled() && !XR::EnableHMD(true))
    {
        UE_LOG(LogTemp,Warning,TEXT("AC2 VR requested but OpenXR is unavailable. Starting in desktop mode."));
        return {};
    }
    auto V=MakeShared<FAC2VR>();
    V->HUD=Owner;
    V->PC=Controller;
    V->Mode=Owner->GetWorld()->GetAuthGameMode<AAC2GameMode>();
    if(!FParse::Param(FCommandLine::Get(),TEXT("AC2VRSmoke")))V->Settings.Load(GGameUserSettingsIni);
    V->Preview=Sim;
    V->Hand=V->Settings.Left?0:1;
    const FVector2D Size(Width,Height);
    V->Texture.Reset(FWidgetRenderer::CreateTargetFor(Size,TF_Bilinear,false));
    if(!V->Texture.IsValid())return {};
    V->Renderer=new FWidgetRenderer(false,true);
    V->Window=SNew(SVirtualWindow).Size(Size);
    V->Window->SetIsFocusable(true);
    V->Window->SetContent(SNew(SOverlay)
        +SOverlay::Slot().Padding(FMargin(0,Top,0,Height-Bottom))[SAssignNew(V->Retail,SOverlay)]
        +SOverlay::Slot()[SAssignNew(V->Panel,SAC2VRPanel).Owner(V).Directory(V->Mode->DatDirectory)]);
    FSlateApplication::Get().RegisterVirtualWindow(V->Window.ToSharedRef());
    FSlateApplication::Get().RegisterInputPreProcessor(V,0);
    if(Sim)
    {
        V->PreviewBrush.SetResourceObject(V->Texture.Get());
        V->PreviewBrush.ImageSize=Size;
        V->PreviewBrush.DrawAs=ESlateBrushDrawType::Image;
        auto Image=SNew(SImage).Image(&V->PreviewBrush);
        V->PreviewImage=Image;
        Owner->GetWorld()->GetGameViewport()->AddViewportWidgetContent(
            SAssignNew(V->PreviewRoot,SScaleBox).Stretch(EStretch::ScaleToFit).Visibility(EVisibility::HitTestInvisible)[Image],60);
    }
    else
    {
        UAC2VRLayer* Quad=NewObject<UAC2VRLayer>(Owner);
        Quad->SetTexture(V->Texture.Get());
        Quad->SetPriority(10);
        Quad->RegisterComponent();
        V->Layer=Quad;
    }

    Owner->SetActorTickEnabled(true);
    UE_LOG(LogTemp,Display,TEXT("AC2 VR ready (%s)"),Sim?TEXT("preview"):TEXT("OpenXR"));
    return V;
}

void FAC2VR::Add(const TSharedRef<SWidget>& Widget,int32 Order)
{
    Retail->AddSlot(Order)[Widget];
    if(Order>=45){Popups.Add(&Widget.Get());++Modal;ResetInput();Menu(EPage::Closed);}
}
void FAC2VR::Remove(const TSharedRef<SWidget>& Widget)
{
    if(Retail->RemoveSlot(Widget) && Popups.Remove(&Widget.Get()))
        Modal=FMath::Max(0,Modal-1);
}

void FAC2VR::Stop()
{
    ResetInput();
    if(FSlateApplication::IsInitialized())
    {
        auto& App=FSlateApplication::Get();
        App.UnregisterInputPreProcessor(AsShared());
        App.UnregisterVirtualWindow(Window.ToSharedRef());
    }
    if(PreviewRoot)
        if(auto* Viewport=HUD->GetWorld()->GetGameViewport())Viewport->RemoveViewportWidgetContent(PreviewRoot.ToSharedRef());
    if(Cues.IsValid())Cues->DestroyComponent();
    if(Mode && Mode->Network)Mode->Network->MotionCombat=false;
    if(Layer.IsValid())Layer->DestroyComponent();
    if(auto* P=Player.Get())
    {
        P->VRMoving=P->VRPresentation=false;
        P->Camera->AttachToComponent(P->Boom,FAttachmentTransformRules::SnapToTargetNotIncludingScale,USpringArmComponent::SocketName);
        P->Boom->bInheritPitch=true;
        P->Boom->SetUsingAbsoluteRotation(false);
        P->Boom->SetRelativeRotation(FRotator::ZeroRotator);
        P->Boom->bUsePawnControlRotation=true;
        P->Boom->TargetArmLength=P->bThirdPerson?P->ThirdPersonDistance:0;
        if(Base.IsValid())Base->DestroyComponent();
    }
    HUD=nullptr;
    BeginCleanup(Renderer);
    Renderer=nullptr;
}

void FAC2VR::Center()
{
    const FRotator Yaw(0,Look.Yaw,0);
    Surface=FTransform(Yaw,Head+Yaw.Vector()*118.);
    Centered=true;
    if(auto* Quad=Layer.Get())
    {
        Quad->SetQuadSize(Settings.Dimensions());
        Quad->SetWorldTransform(Surface);
    }
}

void FAC2VR::Track()
{
    if(!Preview)XR::GetOrientationAndPosition(Look,Head);
    auto* P=Cast<AAC2Explorer>(PC->GetPawn());
    if(P && Player.Get()!=P)
    {
        Player=P;
        P->VRPresentation=true;
        // The spring arm keeps collision and the saved third-person distance.
        // Keep its pitch level and let UCameraComponent apply head tracking exactly once.
        P->Boom->bInheritPitch=false;
        auto* Anchor=NewObject<USceneComponent>(P);
        Anchor->SetupAttachment(P->Boom,USpringArmComponent::SocketName);
        Anchor->SetRelativeLocation(-Head);
        Anchor->RegisterComponent();
        P->Camera->AttachToComponent(Anchor,FAttachmentTransformRules::SnapToTargetNotIncludingScale);
        Base=Anchor;
        if(P->bThirdPerson==Settings.First)P->ToggleView();
        Preset=NAME_None;
        Centered=false;
    }
    if(InWorld!=Mode->InWorld())
    {
        InWorld=Mode->InWorld();
        Menu(EPage::Closed);
        Centered=false;
    }
    // OpenXR can report the first valid floor-relative pose after BeginPlay.
    const bool HasPose=Preview || XR::HasValidTrackingPosition();
    if(HasPose && !HadPose)
    {
        if(Base.IsValid())Base->SetRelativeLocation(Base->GetRelativeRotation().RotateVector(-Head));
        Centered=false;
    }
    HadPose=HasPose;
    if(!Centered)Center();
    if(P && !Preset.IsNone())
    {
        if(!P->bThirdPerson)SetView("First");
        else PlaceView();
    }
    for(int I=0;I<2;++I)
    {
        Grip[I]={};
        auto& R=Aim[I];
        R={};
        if(Preview)
        {
            if(I!=Hand)continue;
            const auto& G=PreviewImage->GetCachedGeometry();
            R.Pixel=G.AbsoluteToLocal(FSlateApplication::Get().GetCursorPos());
            R.OnPanel=G.IsUnderLocation(FSlateApplication::Get().GetCursorPos());
            R.Valid=R.OnPanel;
            R.Direction=FVector(118,(R.Pixel.X-Width/2)*Settings.Dimensions().X/Width,
                (Height/2-R.Pixel.Y)*Settings.Dimensions().Y/Height).GetSafeNormal();
            continue;
        }
        FXRMotionControllerState Pose;
        XR::GetMotionControllerState(HUD,EXRSpaceType::XRTrackingSpace,I?EControllerHand::Right:EControllerHand::Left,
                                     EXRControllerPoseType::Aim,Pose);
        if(Pose.bValid && Pose.TrackingStatus==ETrackingStatus::Tracked &&
           !Pose.ControllerLocation.ContainsNaN() && Pose.ControllerRotation.IsNormalized())
        {
            R.Tracked=true;
            R.Origin=Pose.ControllerLocation;
            R.Direction=Pose.ControllerRotation.GetForwardVector();
            R.Valid=true;
        }
        else if(I==Hand && Drag!=I)
        {
            // Seated users can still point with their gaze when no hand is tracked.
            R.Origin=Head;
            R.Direction=Look.Vector();
            R.Valid=true;
        }
        FXRMotionControllerState PoseGrip;
        XR::GetMotionControllerState(HUD,EXRSpaceType::XRTrackingSpace,I?EControllerHand::Right:EControllerHand::Left,
                                     EXRControllerPoseType::Grip,PoseGrip);
        if(HasPose && PoseGrip.bValid && PoseGrip.TrackingStatus==ETrackingStatus::Tracked &&
           !PoseGrip.ControllerLocation.ContainsNaN() && PoseGrip.ControllerRotation.IsNormalized())
            Grip[I]={PoseGrip.ControllerLocation,PoseGrip.ControllerRotation,true};
        R.OnPanel=R.Valid && Project(Surface,Settings.Dimensions(),R.Origin,R.Direction,R.Pixel);
    }
}
bool FAC2VR::Gameplay() const
{
    return Mode && Mode->InWorld() && !Mode->WantsPortalSpace() && !Modal &&
        (!HUD->CharacterUI || !HUD->CharacterUI->IsOpen());
}
bool FAC2VR::Blocked() const
{
    return !Gameplay() || Keyboard || Page!=EPage::Closed || HUD->GameUI->ChatActive() ||
        HUD->GameUI->OptionsOpen() || HUD->GameUI->OptionConfirmationOpen() || PC->IsMoveInputIgnored();
}

void FAC2VR::Move(float Delta)
{
    auto* P=Player.Get();
    if(!P)return;
    P->VRMoving=false;
    const auto Right=Sticks[Settings.Swap?0:1];
    if(FMath::Abs(Right.Y)>.55 && Aim[Hand].OnPanel && Page==EPage::Closed &&
       FPlatformTime::Seconds()>=ScrollAt && !Panel->Covers(Aim[Hand].Pixel))
    {
        Route(Aim[Hand].Pixel,EKeys::MouseWheelAxis,false,Right.Y>0?1:-1);
        ScrollAt=FPlatformTime::Seconds()+.16;
    }
    if(Blocked() || P->IsHeld() || P->bDead)
    {
        Velocity=FVector2D::ZeroVector;
        return;
    }
    auto Control=PC->GetControlRotation();
    const double Degrees=Turn.Step(Right.X,Delta,Settings.Smooth);
    if(Degrees!=0)
    {
        if(!Settings.Smooth)CancelWeapons();
        Control.Yaw+=Degrees;
        PC->SetControlRotation(Control);
        P->SetActorRotation(FRotator(0,P->GetActorRotation().Yaw+Degrees,0));
        // Pivot the first-person camera around the current headset, including room-scale lean.
        if(!P->bThirdPerson && Base.IsValid())
        {
            const auto Offset=Base->GetRelativeLocation()+Head;
            Base->SetRelativeLocation(Offset.RotateAngleAxis(-Degrees,FVector::UpVector)-Head);
        }
    }
    const FVector2D Input=Stick(Sticks[Settings.Swap?1:0]);
    Velocity=FMath::Vector2DInterpConstantTo(Velocity,Input,Delta,6.f);
    if(Velocity.IsNearlyZero())return;
    P->StopAutoRun();
    P->VRMoving=true;
    P->SetRunning(!Settings.Walk && !PC->WalkKeyDown());
    const FRotator Basis(0,Settings.Head?Control.Yaw+Look.Yaw:P->GetActorRotation().Yaw,0);
    P->AddMovementInput(Basis.RotateVector(FVector(Velocity.Y,Velocity.X,0)),Settings.Speed*.25);
}

void FAC2VR::Update(float Delta)
{
    Track();
    const bool Active=Preview || ((!FApp::UseVRFocus() || FApp::HasVRFocus()) &&
        XR::GetHMDWornState()!=EHMDWornState::NotWorn);
    if(!Active || Mode->WantsPortalSpace())
    {
        if(WasActive)ResetInput();
        if(Page!=EPage::Closed || Keyboard)Menu(EPage::Closed);
    }
    if(Active && !WasActive)Center();
    WasActive=Active;
    if(Active && !Mode->WantsPortalSpace())
    {
        if(Drag!=INDEX_NONE && !Aim[Drag].OnPanel)CancelDrag();
        Point(Drag!=INDEX_NONE?Drag:Hand);
        Move(Delta);
    }
    TickWeapons(Delta);
    // Preview the recipient using the same obstruction and triangle tests as a click.
    // Avoid per-frame mesh traversal. A click always traces again with the current pose.
    const auto& Ray=Aim[Hand];
    if(!Active || !Ray.OnPanel || (!Ray.Tracked && !Preview) || Drag!=INDEX_NONE || Blocked() ||
        !Mode->Network || !Base.IsValid() || Panel->Covers(Ray.Pixel) ||
        HUD->GameUI->OwnsPointer(Ray.Pixel-FVector2D(0,Top)))
    {
        PointedName.Reset();
        CheckAimAt=0;
    }
    else if(FPlatformTime::Seconds()>=CheckAimAt)
    {
        CheckAimAt=FPlatformTime::Seconds()+.1;
        const auto& Frame=Base->GetComponentTransform();
        const FString Id=Mode->Network->WorldTargetAtRay(Frame.TransformPosition(Ray.Origin),Frame.TransformVectorNoScale(Ray.Direction));
        PointedName=Id.IsEmpty()?FString():Mode->Network->ObjectName(Id);
    }
    Panel->Refresh();
    Renderer->DrawWindow(Texture.Get(),Window->GetHittestGrid(),Window.ToSharedRef(),1.f,
        FVector2D(Width,Height),Delta);
}
void FAC2VR::CancelDrag()
{
    if(Drag==INDEX_NONE)return;
    Drag=INDEX_NONE;
    LastClick=-1;
    if(FSlateApplication::IsInitialized())
        if(auto User=FSlateApplication::Get().GetUser(0))User->ReleaseCapture(7);
}
void FAC2VR::ResetInput()
{
    CancelWeapons();
    CancelDrag();
    Sticks[0]=Sticks[1]=Velocity=FVector2D::ZeroVector;
    for(int32 I=0;I<Count;++I)
    {
        if(Held[I]=="Jump" && Player.IsValid())Player->EndJump();
        Held[I]=NAME_None;
        States[I]={};
    }
    if(Player.IsValid()){Player->StopAutoRun();Player->VRMoving=false;}
}

void FAC2VR::Point(int32 Index)
{
    const auto& R=Aim[Index];
    if(!R.OnPanel || (Drag==INDEX_NONE && (Page!=EPage::Closed || Panel->Covers(R.Pixel))))return;
    if(!Modal && Gameplay() && Drag==INDEX_NONE && !HUD->GameUI->OwnsPointer(R.Pixel-FVector2D(0,Top)))return;
    if(!R.Pixel.Equals(LastPoint,.25))Route(R.Pixel);
}

void FAC2VR::Route(FVector2D Point,FKey Key,bool Down,float Wheel,bool Twice)
{
    auto& App=FSlateApplication::Get();
    auto Hits=Window->GetHittestGrid().GetBubblePath(Point,0,false,0);
    FWidgetPath Path(Hits);
    TSet<FKey> Pressed;
    if(Drag!=INDEX_NONE && (!Key.IsValid() || Down))Pressed.Add(DragKey);
    // Same Slate user as AC2 text focus. A separate pointer avoids capturing the desktop mouse.
    const FPointerEvent Event(0,7,Point,LastPoint,Pressed,Key,Wheel,FModifierKeysState());
    LastPoint=Point;
    if(Wheel!=0)App.RouteMouseWheelOrGestureEvent(Path,Event);
    else if(!Key.IsValid())App.RoutePointerMoveEvent(Path,Event,false);
    else if(Twice)App.RoutePointerDoubleClickEvent(Path,Event);
    else if(Down)App.RoutePointerDownEvent(Path,Event);
    else App.RoutePointerUpEvent(Path,Event);
}
void FAC2VR::Release()
{
    if(Drag==INDEX_NONE)return;
    const auto R=Aim[Drag];
    Drag=INDEX_NONE;
    if(R.Valid && R.OnPanel && Base.IsValid() && HUD->GameUI)
    {
        const auto& Frame=Base->GetComponentTransform();
        HUD->GameUI->VRReleaseRay.Emplace(Frame.TransformPosition(R.Origin),Frame.TransformVectorNoScale(R.Direction));
    }
    Route(R.OnPanel?R.Pixel:LastPoint,DragKey);
    if(HUD->GameUI)HUD->GameUI->VRReleaseRay.Reset();
}
void FAC2VR::Pointer(FKey Key,bool Down,int32 Index)
{
    if(!Down)
    {
        if(Drag==Index && Key==DragKey)Release();
        return;
    }
    if(Drag!=INDEX_NONE || Mode->WantsPortalSpace())return;
    const auto R=Aim[Index];
    if(!R.Valid)return;
    Hand=Index;
    if(R.OnPanel && Panel->Click(R.Pixel))return;
    if(Page!=EPage::Closed)return;
    const FVector2D Local=R.Pixel-FVector2D(0,Top);
    const bool UI=Modal || !Gameplay() || (R.OnPanel && HUD->GameUI->OwnsPointer(Local));
    if(UI && (!R.OnPanel || R.Pixel.Y<Top || R.Pixel.Y>=Bottom))return;
    if(!UI && (!R.Tracked && !Preview))return;
    if(!UI && (Blocked() || !Base.IsValid()))return;
    const double Now=FPlatformTime::Seconds();
    bool Twice=Key==EKeys::LeftMouseButton && Key==LastKey && Now-LastClick<.42;
    LastKey=Key;LastClick=Now;
    if(UI)
    {
        Twice &= LastTarget.IsEmpty() && (ClickPoint-R.Pixel).Size()<14;
        LastTarget.Reset(); ClickPoint=R.Pixel;
        Route(R.Pixel);
        DragKey=Key;Drag=Index;
        Route(R.Pixel,Key,true,0,Twice);
    }
    else
    {
        const auto& Frame=Base->GetComponentTransform();
        SAC2GameUI::FWorldPick Pick;
        Pick.HasRay=true;
        Pick.Origin=Frame.TransformPosition(R.Origin);
        Pick.Direction=Frame.TransformVectorNoScale(R.Direction);
        if(Mode->Network)Pick.ObjectId=Mode->Network->WorldTargetAtRay(Pick.Origin,Pick.Direction);
        Twice &= !Pick.ObjectId.IsEmpty() && LastTarget==Pick.ObjectId;
        LastTarget=Pick.ObjectId;
        ClickPoint=FVector2D(-100,-100);
        HUD->GameUI->WorldClick(Key,Twice,&Pick);
    }
    if(Twice)LastClick=-1;
}

void FAC2VR::Menu(EPage Next)
{
    CancelDrag();
    CancelWeapons();
    Page=Next;
    Choosing=INDEX_NONE;
    Keyboard=false;Shift=false;
    if(Page!=EPage::Closed)
    {
        Center();
        if(Player.IsValid())Player->StopAutoRun();
    }
    if(Panel)Panel->Refresh();
}

int32 FAC2VR::ShortcutLabels(TArray<FString>& Labels) const
{
    const auto& UI=*HUD->GameUI;
    // Use the painted row, including during a smooth scroll, just like ActivateShortcut.
    Labels.SetNum(10);
    for(int32 I=0;I<10;++I)
    {
        const int32 Slot=FAC2ShortcutGrid::Index(UI.ShortcutTopRow,I,UI.ShortcutRows);
        if(Slot==INDEX_NONE || UI.Shortcuts[Slot].IsEmpty())continue;
        if(!UI.Shortcuts[Slot].Text.IsEmpty())
        {
            Labels[I]=TEXT("Text");
            continue;
        }
        const FName Key(*FString::Printf(TEXT("ShortcutSlot%d"),I));
        if(const auto* Info=UI.Hints.Find(Key))
        {
            // The first line of the native tooltip is the resolved skill, item or recipe.
            int32 End;
            Labels[I]=Info->FindChar('\n',End)?Info->Left(End):*Info;
        }
        if(Labels[I].IsEmpty())Labels[I]=TEXT("Use");
    }
    return UI.ShortcutTopRow+1;
}

void FAC2VR::OpenKeyboard()
{
    Menu(EPage::Closed);
    if(Player.IsValid())Player->StopAutoRun();
    Keyboard=true;
    KeyboardTop=false;
    // Chat has just become visible, so its last painted geometry may be stale.
    if(HUD->GameUI->ChatActive())
        KeyboardTop=HUD->GameUI->ChatRect().Bottom+Top>Height/2;
    else if(const auto Focus=FSlateApplication::Get().GetKeyboardFocusedWidget())
    {
        const auto& G=Focus->GetCachedGeometry();
        KeyboardTop=G.LocalToAbsolute(G.GetLocalSize()*.5).Y>Height/2;
    }
}

void FAC2VR::Type(const FString& Key)
{
    if(Key==TEXT("Shift")){ Shift=!Shift; return; }
    if(Key==TEXT("Move")){ KeyboardTop=!KeyboardTop;return; }
    const auto Focus=FSlateApplication::Get().GetKeyboardFocusedWidget();
    if(!Focus || (Focus->GetType()!=TEXT("SAC2TextEntry") && Focus->GetType()!=TEXT("SEditableText")))return;
    const FKey Special=Key==TEXT("Delete")?EKeys::BackSpace:Key==TEXT("Enter")?EKeys::Enter:EKeys::Invalid;
    if(Special.IsValid())
    {
        Focus->OnKeyDown(Focus->GetCachedGeometry(),FKeyEvent(Special,FModifierKeysState(),0,false,0,0));
        if(Special==EKeys::Enter)Keyboard=false;
    }
    else if(!Key.IsEmpty())
        Focus->OnKeyChar(Focus->GetCachedGeometry(),FCharacterEvent(Key==TEXT("Space")?' ':Key[0],FModifierKeysState(),0,false));
}
void FAC2VR::Save()
{
    if(!FParse::Param(FCommandLine::Get(),TEXT("AC2VRSmoke")))Settings.Save(GGameUserSettingsIni);
    if(Layer.IsValid())Layer->SetQuadSize(Settings.Dimensions());
}

void FAC2VR::Do(FName Id,int32 Index)
{
    if(Modal)
    {
        if(Id=="Back" || Id=="Menu")
            if(auto Focus=FSlateApplication::Get().GetKeyboardFocusedWidget())
                Focus->OnKeyDown(Focus->GetCachedGeometry(),FKeyEvent(EKeys::Escape,FModifierKeysState(),0,false,0,0));
        return;
    }
    if(Id=="Menu"){Menu(Page==EPage::Closed?EPage::Views:EPage::Closed);return;}
    if(Id=="Dismiss"){Menu(EPage::Closed);return;}
    if(Id=="Bindings" || Id=="Views" || Id=="Comfort")Choosing=INDEX_NONE;
    if(Id=="Views"){Page=EPage::Views;return;}
    if(Id=="Cameras"){Page=EPage::Cameras;return;}
    if(Id=="Comfort"){Page=EPage::Comfort;return;}
    if(Id=="Bindings"){Page=EPage::Bindings;return;}
    if(Id=="Shortcuts"){Menu(EPage::Shortcuts);return;}
    if(Id=="More"){PageTwo=!PageTwo;return;}
    if(Id=="Weapons"){Menu(EPage::Weapons);return;}
    if(Id=="SpellNext" || Id=="SpellPrev"){CycleSpell(Id=="SpellNext"?1:-1);return;}
    if(Id=="Center")
    {
        CancelWeapons();
        if(Base.IsValid())
        {
            Base->SetRelativeLocation(Base->GetRelativeRotation().RotateVector(-Head));
            if(Player.IsValid())PC->SetControlRotation(FRotator(0,Player->GetActorRotation().Yaw-Look.Yaw,0));
        }
        Center();return;
    }
    if(Id=="Keyboard")
    {
        if(Keyboard)Menu(EPage::Closed);
        else OpenKeyboard();
        return;
    }
    if(Id=="Back")
    {
        if(Page!=EPage::Closed || Keyboard)Menu(EPage::Closed);
        else if(Gameplay())PC->CloseUI();
        else if(HUD->CharacterUI)HUD->CharacterUI->OnKeyDown(HUD->CharacterUI->GetCachedGeometry(),
            FKeyEvent(EKeys::Escape,FModifierKeysState(),0,false,0,0));
        return;
    }
    const FString Name=Id.ToString();
    if(Name.StartsWith(TEXT("Choose")))
    {
        Choosing=FCString::Atoi(*Name.Mid(6));
        CommandPage=Commands().IndexOfByPredicate([&](auto& C){return C.Id==Settings.Actions[Choosing];})/12;
        return;
    }
    if(Id=="MoreActions"){CommandPage=(CommandPage+1)%FMath::DivideAndRoundUp(Commands().Num(),12);return;}
    if(Id=="CancelBinding"){Choosing=INDEX_NONE;return;}
    if(Name.StartsWith(TEXT("Assign")) && Choosing>=0 && Choosing<AC2VR::Menu)
    {
        const int32 N=FCString::Atoi(*Name.Mid(6));
        if(Commands().IsValidIndex(N))Settings.Actions[Choosing]=Commands()[N].Id;
        Choosing=INDEX_NONE;
    }
    else if(Id=="Motion")
    {
        CancelWeapons();Settings.Motion=!Settings.Motion;
        if(auto* N=Mode->Network.Get())
        {
            N->MotionCombat=Settings.Motion && !Preview;
            if(N->MotionCombat && N->RequestedCombat())N->SetCombat(true);
        }
    }
    else if(Id=="ShortDraw")Settings.DrawLength=FMath::Max(35,Settings.DrawLength-5);
    else if(Id=="LongDraw")Settings.DrawLength=FMath::Min(85,Settings.DrawLength+5);
    else if(Name.StartsWith(TEXT("Prepare")))
    {
        const uint32 IdNumber=FCString::Atoi(*Name.Mid(7));
        if(SpellList().Contains(IdNumber))Spell=IdNumber;
        return;
    }
    else if(Id=="Turn")Settings.Smooth=!Settings.Smooth;
    else if(Id=="Heading")Settings.Head=!Settings.Head;
    else if(Id=="Swap")Settings.Swap=!Settings.Swap;
    else if(Id=="Walk"){Settings.Walk=!Settings.Walk;if(Player.IsValid())Player->SetRunning(!Settings.Walk);}
    else if(Id=="Speed")Settings.Speed=Settings.Speed%4+1;
    else if(Id=="Hand"){CancelWeapons();Settings.Left=!Settings.Left;Hand=Settings.Left?0:1;}
    else if(Id=="Smaller")Settings.Size=FMath::Max(0,Settings.Size-1);
    else if(Id=="Larger")Settings.Size=FMath::Min(3,Settings.Size+1);
    else if(Id=="Defaults")
    {
        const FSettings Default;
        for(int I=0;I<Count;++I)Settings.Actions[I]=Default.Actions[I];
        Settings.Swap=Settings.Left=false;Hand=1;
    }
    else if(Name.StartsWith(TEXT("Prev")) || Name.StartsWith(TEXT("Next")))
        Settings.Cycle(FCString::Atoi(*Name.Mid(4)),Name.StartsWith(TEXT("Prev"))?-1:1);
    else
    {
        if(!Gameplay() || !Player.IsValid())return;
        auto* P=Player.Get();
        if(Id=="First" || Id=="Third" || Id=="View" || Id=="ZoomIn" || Id=="ZoomOut" ||
           Id=="Shoulder" || Id=="Swing" || Id=="Self" || Id=="Ground" || Id=="Overhead")
        {
            SetView(Id);
            if(Page!=EPage::Comfort)Menu(EPage::Closed);
            Save();
            return;
        }
        if(Id=="ShortcutUp" || Id=="ShortcutDown"){HUD->GameUI->Action(Id);return;}
        Menu(EPage::Closed);
        if(Id=="Chat"){PC->Chat();if(HUD->GameUI->ChatActive())OpenKeyboard();}
        else if(Id=="Options")HUD->GameUI->ToggleOptions();
        else if(Id=="Inventory" || Id=="Stats" || Id=="Map" || Id=="Skills" || Id=="Social" || Id=="Quests")
            HUD->GameUI->Action(Id);
        else if(!Blocked())
        {
            if(Id=="Combat")Mode->SetCombat(!(Mode->Network?Mode->Network->RequestedCombat():Mode->InCombat()));
            else if(Id=="Use")PC->UseTarget();
            else if(Id=="Target")PC->Select();
            else if(Id=="Jump")P->StartJump();
            else if(Id=="AutoRun")P->ToggleAutoRun();
            else if(Name.StartsWith(TEXT("Slot")))HUD->GameUI->ActivateShortcut(FCString::Atoi(*Name.Mid(4))-1);
        }
        return;
    }
    Save();
}

const FSlateBrush* FAC2VR::Art(uint32 Id) const
{
    auto& UI=*HUD->GameUI;
    UI.Native.LoadImage(Id,*UI.Assets);
    return UI.Native.Brush(Id);
}

const FSlateBrush* FAC2VR::Icon(FName Id) const
{
    if(Page!=EPage::Views || !Mode->InWorld())return nullptr;
    static const TMap<FName,FString> Buttons={{"Inventory","InventoryButton"},{"Skills","SkillButton"},
        {"Quests","QuestButton"},{"Social","SocialButton"},{"Options","OptionButton"},
        {"Map","NavigationButton"},{"Stats","ExaminationButton"}};
    if(const auto* Button=Buttons.Find(Id))
    {
        const auto Token=FAC2UILayout::Token(**Button);
        const auto& Native=HUD->GameUI->Native;
        for(const auto& Node:Native.Nodes)if(Node.Id==Token)
            for(const auto& Art:Node.Media)if(auto* Image=Native.Brush(Art.Image))return Image;
    }
    return nullptr;
}

bool FAC2VR::Input(FKey Key,float Value,bool Axis)
{
    if(Key==EKeys::F10)
    {
        if(Value>0)Do("Menu",Hand);
        return true;
    }
    FString K=Key.GetFName().ToString();
    if(!K.RemoveFromStart(TEXT("OculusTouch_")) && !K.RemoveFromStart(TEXT("ValveIndex_")))return false;
    if(!WasActive)return true;
    const int32 Index=K.StartsWith(TEXT("Left_"))?0:1;
    if(Axis)
    {
        if(K.EndsWith(TEXT("Thumbstick_X"))){Sticks[Index].X=Value;return true;}
        if(K.EndsWith(TEXT("Thumbstick_Y"))){Sticks[Index].Y=Value;return true;}
        if(!K.EndsWith(TEXT("Trigger_Axis")) && !K.EndsWith(TEXT("Grip_Axis")))return false;
        K=K.LeftChop(4)+TEXT("Click");
    }
    if(K==TEXT("Left_A_Click"))K=TEXT("Left_X_Click");
    if(K==TEXT("Left_B_Click"))K=TEXT("Left_Y_Click");
    for(int32 I=0;I<Count;++I)
    {
        if(K!=Controls[I].Key)continue;
        if(!States[I].Update(Axis,Value))return true;
        const bool Down=States[I].Down;
        if(Down)
        {
            const bool Trigger=I==LeftTrigger || I==RightTrigger;
            const auto& Ray=Aim[Index];
            const bool OverUI=Ray.OnPanel && (Panel->Covers(Ray.Pixel) ||
                HUD->GameUI->OwnsPointer(Ray.Pixel-FVector2D(0,Top)));
            Held[I]=Trigger && (OverUI || Page!=EPage::Closed || Keyboard || !Gameplay())?FName("Select"):Settings.Actions[I];
            if(!OverUI && CanFight())
            {
                if(TriggerWeapon(I,Index))Held[I]="Weapon";
                else if(Weapon[0].Kind==EWeapon::Caster)
                {
                    if(I==A && Held[I]=="Use")Held[I]="SpellNext";
                    if(I==B && Held[I]=="Back")Held[I]="SpellPrev";
                }
            }
            else if(Held[I]=="Weapon")Held[I]=NAME_None;
        }
        const auto Action=Held[I];
        if(Action=="Weapon")WeaponButton(I,Down);
        else if(Action=="Select" || Action=="Inspect")
            Pointer(Action=="Select"?EKeys::LeftMouseButton:EKeys::RightMouseButton,Down,Index);
        else if(Down && !Action.IsNone() && (I==AC2VR::Menu || Action=="Back" || Action=="Menu" ||
            (Page==EPage::Closed && (!Keyboard || Action=="Keyboard"))))Do(Action,Index);
        else if(!Down && Action=="Jump" && Player.IsValid())Player->EndJump();
        if(!Down)Held[I]=NAME_None;
        return true;
    }
    return false;
}
bool FAC2VR::HandleKeyDownEvent(FSlateApplication&,const FKeyEvent& E)
{
    return !E.IsRepeat() && Input(E.GetKey(),1,false);
}
bool FAC2VR::HandleKeyUpEvent(FSlateApplication&,const FKeyEvent& E){return Input(E.GetKey(),0,false);}
bool FAC2VR::HandleAnalogInputEvent(FSlateApplication&,const FAnalogInputEvent& E)
{
    return Input(E.GetKey(),E.GetAnalogValue(),true);
}
bool FAC2VR::HandleMouseButtonDownEvent(FSlateApplication&,const FPointerEvent& E)
{
    if(!Preview || !PreviewImage->GetCachedGeometry().IsUnderLocation(E.GetScreenSpacePosition()))return false;
    Track();
    Pointer(E.GetEffectingButton(),true,Hand);
    return true;
}
bool FAC2VR::HandleMouseButtonDoubleClickEvent(FSlateApplication& App,const FPointerEvent& E)
{
    return HandleMouseButtonDownEvent(App,E);
}
bool FAC2VR::HandleMouseButtonUpEvent(FSlateApplication&,const FPointerEvent& E)
{
    if(!Preview)return false;
    Pointer(E.GetEffectingButton(),false,Hand);
    return true;
}
bool FAC2VR::HandleMouseWheelOrGestureEvent(FSlateApplication&,const FPointerEvent& E,const FPointerEvent*)
{
    if(!Preview || !Aim[Hand].OnPanel || Page!=EPage::Closed)return false;
    Route(Aim[Hand].Pixel,EKeys::MouseWheelAxis,false,E.GetWheelDelta());
    return true;
}

// CameraManager::ShoulderView, LookAtSelf, SwingOutLeft, LookAtGround and
// SetMapView in admin 7148 / Legions 7160. Native distances are metres.
// Change the boom's vantage point, never the tracked viewer's pitch.
void FAC2VR::PlaceView()
{
    auto* P=Player.Get();
    if(!P || !Base.IsValid())return;
    auto* Arm=P->Boom.Get();
    const bool Orbit=!Preset.IsNone();
    Arm->bUsePawnControlRotation=!Orbit;
    Arm->SetUsingAbsoluteRotation(Orbit);
    Arm->TargetArmLength=P->bThirdPerson?P->ThirdPersonDistance:0.f;
    if(!Orbit)
    {
        Arm->SetRelativeRotation(FRotator::ZeroRotator);
        Base->SetRelativeRotation(FRotator::ZeroRotator);
        return;
    }
    if(Preset=="Shoulder")Arm->TargetArmLength=130;
    if(Preset=="Overhead")Arm->TargetArmLength=16000;
    const FVector Offset=Preset=="Swing"?FVector(-2.5,5.9,4.75):
        Preset=="Self"?FVector::ForwardVector:
        FVector(-1,0,(Preset=="Overhead" || Preset=="Ground")?1.37:0);
    auto Pose=(-Offset).Rotation();
    Pose.Yaw+=PC->GetControlRotation().Yaw;
    Arm->SetWorldRotation(Pose);
    Base->SetRelativeRotation(FRotator(Preview?0.:-Pose.Pitch,0,0));
}

void FAC2VR::SetView(FName Id)
{
    auto* P=Player.Get();
    if(!P || !Base.IsValid())return;
    const bool Zoom=Id=="ZoomIn" || Id=="ZoomOut";
    const bool First=Id=="View"?P->bThirdPerson:Id=="First";
    if(Zoom)P->ZoomCamera(Id=="ZoomIn"?1:-1);
    else if(First==P->bThirdPerson)P->ToggleView();
    Preset=Zoom || Id=="View" || Id=="Third" || First || Preset==Id?NAME_None:Id;
    Settings.First=!P->bThirdPerson;
    PlaceView();
    Base->SetRelativeLocation(Base->GetRelativeRotation().RotateVector(-Head));
}
