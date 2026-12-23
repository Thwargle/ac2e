#include "AC2GameUI.h"
#include "AC2GameMode.h"
#include "AC2Explorer.h"
#include "AC2Mob.h"
#include "Engine/World.h"
#include "Engine/LocalPlayer.h"
#include "SceneView.h"
#include "Framework/Application/SlateApplication.h"

void SAC2GameUI::CancelCameraGesture()
{
    const bool Active=CameraLeft || CameraRight;
    CameraLeft=CameraRight=CameraDragging=CameraMoved=CameraPrecision=CameraRecapturing=false;CameraDisplacement=FVector2D::ZeroVector;
    if(auto* PC=Mode.IsValid()?Cast<AAC2PlayerController>(Mode->GetWorld()->GetFirstPlayerController()):nullptr)
    {
        PC->CameraSteersPlayer=PC->MouseForward=PC->FreeOrbit=false;
        if(Active){PC->RestoreCursor();FSlateApplication::Get().SetCursorPos(CameraScreenPress);}
    }
}
FReply SAC2GameUI::CameraButtonDown(const FPointerEvent& E)
{
    const auto Button=E.GetEffectingButton();
    if(Button!=EKeys::LeftMouseButton && Button!=EKeys::RightMouseButton)return FReply::Handled();
    auto* PC=Cast<AAC2PlayerController>(Mode->GetWorld()->GetFirstPlayerController());
    if(!PC || Editing || Frontend || !Mode->InWorld())return FReply::Unhandled();
    if(!CameraLeft && !CameraRight)
    {
        CameraPress=Mouse;CameraScreenPress=E.GetScreenSpacePosition();CameraDisplacement=FVector2D::ZeroVector;CameraMoved=false;CameraPrecision=false;
    }
    if(Button==EKeys::LeftMouseButton)CameraLeft=true;
    else {
        // Preserve the object under the cursor before recentering moves the view.
        RightPressPick=PickWorld(Mouse,true);
        CameraRight=true;
        if(const APawn* Pawn=PC->GetPawn()){
            FRotator View=PC->GetControlRotation();
            View.Yaw=Pawn->GetActorRotation().Yaw;
            PC->SetControlRotation(View);
        }
    }
    CameraDragging|=CameraRight;
    PC->MouseForward=CameraRight && CameraLeft;
    PC->CameraSteersPlayer=CameraRight && (CameraMoved || PC->MouseForward);
    PC->FreeOrbit=CameraDragging && !CameraRight;
    CameraMoved|=PC->MouseForward;
    if(CameraDragging && !CameraPrecision)
    {
        PC->bShowMouseCursor=false;
        CameraRecapturing=HasMouseCapture();CameraPrecision=true;
        return FReply::Handled().UseHighPrecisionMouseMovement(SharedThis(this));
    }
    if(HasMouseCapture())return FReply::Handled();
    return FReply::Handled().CaptureMouse(SharedThis(this));
}
FReply SAC2GameUI::CameraMouseMove(const FPointerEvent& E)
{
    auto* PC=Cast<AAC2PlayerController>(Mode->GetWorld()->GetFirstPlayerController());
    auto* P=PC?Cast<AAC2Explorer>(PC->GetPawn()):nullptr;
    if(!P || Editing || Frontend || !Mode->InWorld())
    {CancelCameraGesture();return FReply::Handled().ReleaseMouseCapture();}
    FVector2D Delta=E.GetCursorDelta();
    if(!CameraMoved)
    {
        CameraDisplacement+=Delta;
        if(CameraDisplacement.SizeSquared()<=FSlateApplication::Get().GetDragTriggerDistanceSquared())
            return FReply::Handled();
        CameraMoved=true;
        Delta=CameraDisplacement;
    }
    PC->CameraSteersPlayer=CameraRight && CameraMoved;
    if(!CameraDragging && CameraMoved)
    {
        CameraDragging=true;PC->bShowMouseCursor=false;PC->FreeOrbit=!CameraRight;
    }
    if(CameraDragging)
    {
        // Apply Slate's relative delta once; the ignored pawn mouse axes must not add it again.
        auto Rotation=PC->GetControlRotation();
        const float Sensitivity=.2f*P->MouseSensitivity;
        Rotation.Yaw+=Delta.X*Sensitivity;
        Rotation.Pitch=FMath::Clamp(FRotator::NormalizeAxis(Rotation.Pitch)-Delta.Y*Sensitivity*(P->InvertMouse?-1:1),-80.f,80.f);
        PC->SetControlRotation(Rotation);
        if(!CameraPrecision)
        {
            CameraRecapturing=HasMouseCapture();CameraPrecision=true;
            return FReply::Handled().UseHighPrecisionMouseMovement(SharedThis(this));
        }
    }
    return FReply::Handled();
}
FReply SAC2GameUI::CameraButtonUp(const FPointerEvent& E)
{
    const bool Inspect=E.GetEffectingButton()==EKeys::RightMouseButton && CameraRight && !CameraMoved;
    const bool Select=E.GetEffectingButton()==EKeys::LeftMouseButton && CameraLeft && !CameraMoved && !CameraRight;
    if(E.GetEffectingButton()==EKeys::LeftMouseButton)CameraLeft=false;
    if(E.GetEffectingButton()==EKeys::RightMouseButton)CameraRight=false;
    auto* PC=Cast<AAC2PlayerController>(Mode->GetWorld()->GetFirstPlayerController());
    if(PC){PC->CameraSteersPlayer=CameraRight && CameraMoved;PC->MouseForward=CameraLeft && CameraRight;PC->FreeOrbit=CameraDragging && CameraLeft && !CameraRight;}
    if(CameraLeft || CameraRight)return FReply::Handled();
    const FVector2D Point=CameraScreenPress;
    CameraDragging=CameraPrecision=false;CameraDisplacement=FVector2D::ZeroVector;
    if(PC)PC->RestoreCursor();
    Mouse=CameraPress;
    if(Select)WorldClick(EKeys::LeftMouseButton,false);
    if(Inspect)WorldClick(EKeys::RightMouseButton,false,&RightPressPick);
    return FReply::Handled().ReleaseMouseCapture().SetMousePos(FIntPoint(FMath::RoundToInt(Point.X),FMath::RoundToInt(Point.Y)));
}

bool SAC2GameUI::OwnsPointer(FVector2D Point) const
{
    if(WindowAt(Point))return true;
    if(ShowFps && FpsBounds().ContainsPoint(Point))return true;
    if(Frontend || OptionConfirmationOpen() || OpenOptionChoice!=INDEX_NONE || MapUI.OwnsPointer(Point) || CraftOwnsPointer(Point))return true;
    for(const TCHAR* Panel:{TEXT("ToolbarField"),TEXT("ShortcutField"),TEXT("ChatWindow1"),
        LeftPanelRoot(),RightPanelRoot(),TEXT("Shop"),TEXT("ExternalContainerField")})
        if(Native.Bounds(Panel).Contains(FIntPoint(Point.X,Point.Y)))return true;
    return false;
}
FAC2CursorIcon SAC2GameUI::CursorAt(FVector2D ScreenPoint) const
{
    FAC2CursorIcon Spec;
    const auto Point=GetCachedGeometry().AbsoluteToLocal(ScreenPoint)/Scale;
    if(MapUI.OwnsPointer(Point))MapUI.CursorAt(Point,Spec.Image,Spec.Hotspot);
    else if(OwnsPointer(Point))
    {
        Native.CursorAt(Point,Spec.Image,Spec.Hotspot);
        uint32 Root=0;uint8 Edges=0;
        const bool Resize=ResizeWindow || WindowResizeAt(Point,Root,Edges);
        if(Resize){
            if(ResizeWindow)Edges=ResizeEdges;
            const bool Horizontal=(Edges&3)!=0,Vertical=(Edges&12)!=0;
            Spec.Image=Horizontal&&Vertical?(((Edges&1)!=0)==((Edges&4)!=0)?0x41005998:0x41005999):Horizontal?0x4100599a:0x4100599b;
            Spec.Hotspot=FIntPoint(11,11);
        }else if(Spec.Image>=0x41005998 && Spec.Image<=0x4100599b)Spec={};
    }
    // gmSelectionUI performs world selection with the default pointer. The
    // special targeting cursor belongs to UI actions that explicitly request it.
    return Spec;
}
FString SAC2GameUI::WorldNameAt(FVector2D Point) const
{
    // The selected name is drawn over other names, including when ordinary names are hidden.
    if (Mode.IsValid() && Mode->Network)
        if (const auto* Selected = WorldNameRects.Find(Mode->Network->TargetId); Selected && Selected->ContainsPoint(Point))
            return Mode->Network->TargetId;
    for (const auto& Name : WorldNameRects)
        if (Name.Value.ContainsPoint(Point)) return Name.Key;
    return {};
}
void SAC2GameUI::UpdateHover(const FGeometry& G,double Time)
{
    auto* PC=Mode.IsValid()?Mode->GetWorld()->GetFirstPlayerController():nullptr;
    if(!PC || !PC->bShowMouseCursor || !VisibleWorld() || Frontend)
    {HoverObject.Reset();HoverMob.Reset();return;}
    // The virtual Slate window receives controller coordinates directly.
    if (VRPresentation) { HoverObject.Reset(); HoverMob.Reset(); return; }
    Mouse=G.AbsoluteToLocal(FSlateApplication::Get().GetCursorPos())/Scale;
    if(DragWindow || OwnsPointer(Mouse) || Mouse.X<0 || Mouse.Y<0 || Mouse.X>=Size.X || Mouse.Y>=Size.Y)
    {HoverObject.Reset();HoverMob.Reset();return;}
    if(Time<NextHover)return;
    NextHover=Time+.075;
    const auto Pick=PickWorld(Mouse,false);
    HoverObject=Pick.ObjectId;
    HoverMob.Reset();
    if(!Mode->Network && Pick.HasRay)
    {
        const auto& Origin=Pick.Origin;
        const auto& Direction=Pick.Direction;
        FHitResult Hit;
        if(Mode->GetWorld()->LineTraceSingleByChannel(Hit,Origin,Origin+Direction*15000,ECC_Visibility))
            HoverMob=Cast<AAC2Mob>(Hit.GetActor());
    }
}
void SAC2GameUI::InspectTarget(const FString& Id)
{
    if(!Mode.IsValid() || !Mode->Network || Id.IsEmpty())return;
    EndChat();
    LastExamineTarget=Mode->Network->TargetId;
    InspectedObject=Id;SelectedItem=INDEX_NONE;ExamineScroll=0;ExaminedSkill=ExaminedRecipe=0;
    ShowStats=true;RaiseWindow(FAC2UILayout::Token(TEXT("ExaminationField")));
    Mode->Network->Examine(Id);
    if(auto* PC=Cast<AAC2PlayerController>(Mode->GetWorld()->GetFirstPlayerController()))PC->SetCursor(true);
    Rebuild();
}
SAC2GameUI::FWorldPick SAC2GameUI::PickWorld(FVector2D Point,bool IncludeSelf) const
{
    FWorldPick Pick;
    auto* PC=Mode->GetWorld()->GetFirstPlayerController();
    Pick.ObjectId=WorldNameAt(Point);
    if(Mode->Network)
    {
        const ULocalPlayer* Local=PC?PC->GetLocalPlayer():nullptr;
        FSceneViewProjectionData Projection;
        Pick.HasRay=Local && Local->ViewportClient && Local->GetProjectionData(Local->ViewportClient->Viewport,Projection);
        if(Pick.ObjectId.IsEmpty() && Pick.HasRay)
            Pick.ObjectId=Mode->Network->WorldTargetAtPoint(Point,Projection,IncludeSelf);
    }
    else Pick.HasRay=PC && PC->DeprojectScreenPositionToWorld(Point.X,Point.Y,Pick.Origin,Pick.Direction);
    return Pick;
}
bool SAC2GameUI::WorldClick(FKey Button,bool DoubleClick,const FWorldPick* PressPick)
{
    if(!Mode.IsValid() || (!(VRPresentation && PressPick) && OwnsPointer(Mouse)))return false;
    auto* PC=Mode->GetWorld()->GetFirstPlayerController();
    const FWorldPick Pick=PressPick?*PressPick:PickWorld(Mouse,Button==EKeys::RightMouseButton);
    const bool HasRay=Pick.HasRay;
    const auto& Origin=Pick.Origin;
    const auto& Direction=Pick.Direction;
    // gmSelectionUI::Finish3DSelection (Legions): left selects, double-left uses,
    // a short right-click selects and examines after the camera gesture releases.
    if(Mode->Network)
    {
        if (Button==EKeys::RightMouseButton && Mode->Network->AwaitingItemTarget())
        {
            Mode->Network->CancelItemTarget();
            return true;
        }
        const FString& Id=Pick.ObjectId;
        if (Button==EKeys::LeftMouseButton)
        {
            // A Slate double-click follows the first click. Do not also activate
            // the portal itself when that click already applied a glyph to it.
            const bool Followup = DoubleClick && !AppliedItemTarget.IsEmpty() && AppliedItemTarget==Id;
            AppliedItemTarget.Reset();
            if (Mode->Network->AwaitingItemTarget())
            {
                Mode->Network->UseItemOnWorldTarget(Id);
                if (!Mode->Network->AwaitingItemTarget()) AppliedItemTarget=Id;
                return true;
            }
            if (Followup) return true;
        }
        if(Id.IsEmpty() && !HasRay)return false;
        if(Id.IsEmpty()){Mode->Network->ClearTarget();return true;}
        if(Id==Mode->Network->PlayerId && Button==EKeys::RightMouseButton){InspectTarget(Id);return true;}
        const bool Selected=Mode->Network->SelectTarget(Id);
        if(Button==EKeys::RightMouseButton && Selected)InspectTarget(Id);
        else if(DoubleClick && Selected)Mode->Network->UseTarget();
        return true;
    }
    if(!HasRay)return false;
    FHitResult Hit;
    if(Mode->GetWorld()->LineTraceSingleByChannel(Hit,Origin,Origin+Direction*15000,ECC_Visibility))
        if(auto* Mob=Cast<AAC2Mob>(Hit.GetActor()))
        {
            Mode->Target=Mob;
            if (DoubleClick && Button==EKeys::LeftMouseButton && Mob->Health>0) Mode->Attack();
            if(Button==EKeys::RightMouseButton)
            {
                InspectedMob=Mob;SelectedItem=INDEX_NONE;ExamineScroll=0;ShowStats=true;RaiseWindow(FAC2UILayout::Token(TEXT("ExaminationField")));
                if(auto* Controller=Cast<AAC2PlayerController>(PC))Controller->SetCursor(true);
                Rebuild();
            }
            return true;
        }
    Mode->Target=nullptr;
    return true;
}
void SAC2GameUI::ClickWorldCenter(FKey Button,bool DoubleClick)
{
    if(!VisibleWorld() || !Mode.IsValid() || !Mode->InWorld())return;
    const auto Previous=Mouse;Mouse=Size*.5f;
    WorldClick(Button,DoubleClick);
    Mouse=Previous;
}
bool SAC2GameUI::PlaceWorldText(FIntRect& Rect,const TArray<FIntRect>& Occupied,int32 Attempts)
{
    // gm3DTextUI::MakeNewData tests left, up, right and down in that order.
    // FIntRect has exclusive upper bounds, so touching edges are already clear.
    bool Allowed[4]={true,true,true,true};
    for(int32 Step=0;Step<Attempts;++Step)
    {
        const auto* R=Occupied.FindByPredicate([&](const FIntRect& Other){return Rect.Intersect(Other);});
        if(!R)return true;
        const FIntPoint Shifts[]={{R->Min.X-Rect.Max.X,0},{0,R->Min.Y-Rect.Max.Y},
                                 {R->Max.X-Rect.Min.X,0},{0,R->Max.Y-Rect.Min.Y}};
        int32 Best=INDEX_NONE,Distance=MAX_int32;
        for(int32 Side=0;Side<4;++Side)
        {
            const int32 Pixels=FMath::Abs(Shifts[Side].X)+FMath::Abs(Shifts[Side].Y);
            if(Allowed[Side] && Pixels<Distance){Best=Side;Distance=Pixels;}
        }
        Rect+=Shifts[Best];
        Allowed[(Best+2)%4]=false;
    }
    return !Occupied.ContainsByPredicate([&](const FIntRect& Other){return Rect.Intersect(Other);});
}
void SAC2GameUI::BuildWorldText()
{
    WorldNameRects.Reset();
    // Desktop projections are not valid in a tracker-locked layer.
    if(VRPresentation) return;
    if(Frontend || !Mode.IsValid() || Mode->WantsPortalSpace() || !Mode->Network || !Mode->Network->IsWorld())return;
    auto* Net=Mode->Network.Get();auto* PC=Mode->GetWorld()->GetFirstPlayerController();
    if(!PC || !PC->GetPawn())return;
    const FIntRect View(0,0,Size.X,Size.Y);
    const auto* Reticle=Native.Layouts[0x22000005].Find(TEXT("TargettingReticle"));
    auto Tuning=[&](const TCHAR* Key,int32 Default){
        if(Reticle)for(const auto& State:Reticle->States)
            if(State.Id==Reticle->DefaultState || State.Id==FAC2UILayout::Token(TEXT("stateless")))
                if(const auto* Value=State.Attributes.Find(FAC2UILayout::Token(Key)))return int32(*Value);
        return Default;
    };
    const int32 Attempts=FMath::Clamp(Tuning(TEXT("MaxNamePlacementAttempts"),50),1,100);
    const int32 Travel=FMath::Clamp(Tuning(TEXT("FloatyTextTravel"),3),0,20);
    TArray<FIntRect> Occupied;
    auto Place=[&](const TCHAR* Template,const FString& Text,FVector2D Center,float Opacity,TOptional<FLinearColor> Color={})->bool
    {
        const auto Font=Fonts.Get(Native.Layouts[0x22000005].Font(Template,0x4200000c));
        if(!Font)return false;
        const int32 Width=FMath::CeilToInt(Font->Width(Text))+8,Height=Font->Height*FMath::Max(1,Font->Lines(Text,0).Num())+4;
        FIntRect Rect(Center.X-Width/2,Center.Y-Height,Center.X+Width/2+1,Center.Y);
        if(!PlaceWorldText(Rect,Occupied,Attempts))return false;
        if(Rect.Min.X<0 || Rect.Max.X>Size.X || Rect.Min.Y<0 || Rect.Max.Y>Size.Y || OwnsPointer(FVector2D(Rect.Min+Rect.Size()/2)))return false;
        Occupied.Add(Rect);
        const int32 First=Native.Nodes.Num();Native.Template(0x22000005,Template,Rect,View);
        for(int32 I=First;I<Native.Nodes.Num();++I)if(Native.Nodes[I].Kind==FAC2UILayout::Token(TEXT("text")))
        {
            auto& N=Native.Nodes[I];N.Text=Text;N.Opacity=Opacity;if(Color.IsSet())N.SetTextColor(*Color);N.Attributes.Add(FAC2UILayout::Token(TEXT("one_line")),1);
        }
        return true;
    };
    const auto Contacts=Net->RadarContacts(); // Stable object-ID order as the camera and player move.
    const auto* Selected=Contacts.FindByPredicate([&](const auto& C){return C.Id==Net->TargetId;});
    const auto NameColor=Selected?AC2Radar::Resolve(MapUI.RadarData.Look(Selected->Entity),Selected->Health,Selected->Shape,Selected->Selectable,Selected->Color).Color:FLinearColor::White;
    FBox2D SelectionBounds;
    if(Net->ObjectScreenBounds(Net->TargetId,SelectionBounds) && SelectionBounds.Max.X>=0 && SelectionBounds.Min.X<Size.X && SelectionBounds.Max.Y>=0 && SelectionBounds.Min.Y<Size.Y)
    {
        // gm3DTextUI::InitReticle / UpdateReticleInternal: four copies of the DAT corner,
        // rotated in 90-degree steps, with the selected object's name above them.
        const auto* Template=Native.Layouts[0x22000005].Find(TEXT("TargettingReticle"));
        const FIntPoint Corner=Template?Template->Rect.Size()+FIntPoint(1,1):FIntPoint(20,20);
        for(int32 I=0;I<4;++I)
        {
            const FIntPoint Point(FMath::Clamp(int32(I<2?SelectionBounds.Min.X-Corner.X:SelectionBounds.Max.X),0,int32(Size.X)-Corner.X),
                FMath::Clamp(int32(I%2?SelectionBounds.Max.Y:SelectionBounds.Min.Y-Corner.Y),0,int32(Size.Y)-Corner.Y));
            const int32 Start=Native.Nodes.Num();
            Native.Template(0x22000005,TEXT("TargettingReticle"),FIntRect(Point,Point+Corner),FIntRect(0,0,Size.X,Size.Y));
            // The DAT tip points northwest. In screen order TL, BL, TR, BR
            // turn it inward: southeast, northeast, southwest, northwest.
            const float Turns[]={2,1,3,0};
            for(int32 N=Start;N<Native.Nodes.Num();++N)Native.Nodes[N].Rotation=Turns[I]*HALF_PI;
        }
        double LabelY=SelectionBounds.Min.Y-Corner.Y-30;
        if (const auto Vitals=Net->SelectedVitals(); Vitals.IsSet())
        {
            const auto* Stuff=Native.Layouts[0x22000005].Find(TEXT("SelectionStuff"));
            if (Stuff)
            {
                const FIntPoint Extent=Stuff->Rect.Size()+FIntPoint(1,1);
                const FIntPoint Pos(FMath::Clamp(int32(SelectionBounds.GetCenter().X)-Extent.X/2,0,FMath::Max(0,int32(Size.X)-Extent.X)),
                    FMath::Clamp(int32(SelectionBounds.Min.Y)-Corner.Y-Extent.Y,0,FMath::Max(0,int32(Size.Y)-Extent.Y)));
                auto Meter=[&](const TCHAR* Name,float Value,float Max,bool RightFill=false){
                    const float Fraction=Max>0?FMath::Clamp(Value/Max,0.f,1.f):0.f;
                    // gm3DTextUI::DoStuffMeter reverses meters with a right_fill child.
                    Native.Meters.Add(FAC2UILayout::Token(Name),RightFill?1.f-Fraction:Fraction);
                };
                Meter(TEXT("SelectionHealthMeter"),Vitals->Health,Vitals->MaxHealth);
                Meter(TEXT("SelectionPKDamageMeter"),Vitals->PKDamage,Vitals->MaxHealth,true);
                Meter(TEXT("SelectionVigorMeter"),Vitals->Vigor,Vitals->MaxVigor);
                Meter(TEXT("SelectionPKVigorlossMeter"),Vitals->PKVigorLoss,Vitals->MaxVigor,true);
                Native.Template(0x22000005,TEXT("SelectionStuff"),FIntRect(Pos,Pos+Extent),FIntRect(0,0,Size.X,Size.Y));
                LabelY=Pos.Y-30;
            }
        }
        DrawWorldLabel(Net->ObjectName(Net->TargetId),FVector2D(SelectionBounds.GetCenter().X,LabelY),true,NameColor);
    }
    const double Now=Mode->GetWorld()->GetTimeSeconds();
    // DoStory damage hooks are authoritative. Snapshot health changes must never
    // produce a second number (or numbers when loading a wounded character).
    for(const auto& Hit:Net->DamageTexts)
    {
        const float Age=Now-Hit.Born;
        const bool Personal=Hit.Target==Net->PlayerId || Hit.Attacker==Net->PlayerId;
        if(Age<0 || Age>=2 || !(Personal?DamageNumbers:ThirdPartyDamage))continue;
        FVector2D Point;FBox2D Bounds;
        if(Hit.Target==Net->PlayerId)
        {if(!PC->ProjectWorldLocationToScreen(PC->GetPawn()->GetActorLocation()+FVector(0,0,100),Point))continue;}
        else if(Net->ObjectScreenBounds(Hit.Target,Bounds))Point=FVector2D(Bounds.GetCenter().X,Bounds.Min.Y);
        else continue;
        if(!Personal)
        {
            const auto* Contact=Contacts.FindByPredicate([&](const auto& C){return C.Id==Hit.Target;});
            if(!Contact || !Contact->Actor.IsValid() || FVector::DistSquared(Contact->Actor->GetActorLocation(),PC->GetPawn()->GetActorLocation())>FMath::Square(15000.f*ThirdPartyDamageRange))continue;
        }
        const auto Font=Fonts.Get(Native.Layouts[0x22000005].Font(TEXT("DamageTextTemplate"),0x4200000c));
        const float Rise=(Font?Font->Height:17)*Travel*Age/2;
        // Keep selected-object damage above the reticle's name, as gm3DTextUI does.
        Point.Y-=(Hit.Target==Net->TargetId?(Reticle?Reticle->Rect.Height()+1:20)+34:12)+Rise;
        Place(TEXT("DamageTextTemplate"),FString::Printf(TEXT("%lld"),Hit.Damage),Point,1-Age/2);
    }
    if(!ShowObjectNames)return;
    Occupied.Reset(); // Retail lays out names independently of animated damage text.
    if(const auto* R=WorldNameRects.Find(Net->TargetId))
        Occupied.Emplace(int32(R->Left),int32(R->Top),int32(R->Right),int32(R->Bottom));
    const FVector Origin=PC->GetPawn()->GetActorLocation();
    const double RangeSquared=FMath::Square(Mode->bIndoors?5000.:7500.);
    int32 Count=0;
    for(const auto& Contact:Contacts)
    {
        if(Contact.Id==Net->TargetId || Contact.Name.IsEmpty() || FVector::DistSquared2D(Origin,Contact.Actor->GetActorLocation())>RangeSquared)continue;
        if(Count>=64)break;
        FBox2D Bounds;if(!Net->ObjectScreenBounds(Contact.Id,Bounds))continue;
        if(Place(TEXT("NameTextTemplate"),Contact.Name,FVector2D(Bounds.GetCenter().X,Bounds.Min.Y-12),1,AC2Radar::Resolve(MapUI.RadarData.Look(Contact.Entity),Contact.Health,Contact.Shape,Contact.Selectable,Contact.Color).Color)){
            ++Count;
            const auto& R=Occupied.Last();WorldNameRects.Add(Contact.Id,FSlateRect(R.Min.X,R.Min.Y,R.Max.X,R.Max.Y));
        }
    }
}
bool SAC2GameUI::SmokeDamageText(FString& Error)
{
    auto* Net=Mode->Network.Get();
    if(!Net || Net->DamageTexts.IsEmpty()){Error=TEXT("No authoritative damage text events received");return false;}
    const bool Previous=DamageNumbers,PreviousThird=ThirdPartyDamage;
    DamageNumbers=false;ThirdPartyDamage=false;Rebuild();
    const bool Hidden=Native.Find(TEXT("DamageTextTemplate"))==nullptr;
    DamageNumbers=true;Rebuild();
    const bool Visible=Native.Find(TEXT("DamageTextTemplate"))!=nullptr;
    DamageNumbers=Previous;ThirdPartyDamage=PreviousThird;Rebuild();
    if(!Hidden || !Visible){Error=FString::Printf(TEXT("Damage number toggle: hidden=%d visible=%d"),Hidden,Visible);return false;}
    return true;
}
void SAC2GameUI::DrawWorldLabel(const FString& Text,FVector2D Point,bool Center,TOptional<FLinearColor> Color)
{
    if(Text.IsEmpty())return;
    const TCHAR* Template=Center?TEXT("SelectionName"):TEXT("NameTextTemplate");
    const auto Font=Fonts.Get(Native.Layouts[0x22000005].Font(Template,0x4200000c));
    const int32 Width=FMath::Min(int32(Size.X),FMath::Max(80,FMath::CeilToInt((Font?Font:BodyFont)->Width(Text))+12));
    const int32 Height=(Font?Font:BodyFont)->Height*FMath::Max(1,(Font?Font:BodyFont)->Lines(Text,0).Num())+4;
    if(Center)Point.X-=Width*.5;
    Point.X=FMath::Clamp(Point.X,0.,FMath::Max(0.,Size.X-Width));
    Point.Y=FMath::Clamp(Point.Y,0.,FMath::Max(0.,Size.Y-Height));
    const int32 Start=Native.Nodes.Num();
    const FIntRect Rect(Point.X,Point.Y,Point.X+Width,Point.Y+Height);
    if (!Native.Template(0x22000005,Template,Rect,FIntRect(0,0,Size.X,Size.Y))) return;
    if (Center && Mode->Network)
        WorldNameRects.Add(Mode->Network->TargetId,FSlateRect(Rect.Min.X,Rect.Min.Y,Rect.Max.X,Rect.Max.Y));
    for(int32 I=Start;I<Native.Nodes.Num();++I)
        if(Native.Nodes[I].Kind==FAC2UILayout::Token(TEXT("text"))){Native.Nodes[I].Text=Text;if(Color.IsSet())Native.Nodes[I].SetTextColor(*Color);Native.Nodes[I].Attributes.Add(FAC2UILayout::Token(TEXT("one_line")),1);}
}
void SAC2GameUI::BuildPointerFeedback()
{
    if(Frontend || !Mode.IsValid())return;
    const auto* PC=Mode->GetWorld()->GetFirstPlayerController();
    // gmCameraUI::UpdateCamera: the authored, centered crosshair is visible in mouse look.
    if(PC && !PC->bShowMouseCursor)Native.Root(0x22000005,TEXT("MouseLookCursorField"));
    auto BuildHint=[&](const FString& Text,FVector2D Point)
    {
        if(Text.IsEmpty())return;
        // Use the authored tooltip field (background, border and DAT font), not
        // the centered, fixed-height world-name template. Size to all wrapped lines.
        constexpr uint32 Tooltip=0xf7c721aa,TooltipText=0xd5a32d4d;
        const FIntRect View(0,0,Size.X,Size.Y);
        const int32 Start=Native.Nodes.Num();
        if(!Native.Template(0x22000005,Tooltip,FIntRect(0,0,360,100),View))return;
        const auto* TextNode=Native.Find(TooltipText);
        const auto Font=TextNode?Fonts.Get(TextNode->Attr(TEXT("font"),0x4200000c)):BodyFont;
        const int32 Left=TextNode?TextNode->Attr(TEXT("left_margin")):2;
        const int32 Right=TextNode?TextNode->Attr(TEXT("right_margin")):2;
        const int32 Top=TextNode?TextNode->Attr(TEXT("top_margin")):0;
        const int32 Bottom=TextNode?TextNode->Attr(TEXT("bottom_margin")):0;
        Native.Nodes.SetNum(Start);
        if(!Font)return;
        const int32 MaxWidth=FMath::Max(16,FMath::Min(360,int32(Size.X)-8));
        int32 TextWidth=0;
        for(const auto& Line:Font->Lines(Text))TextWidth=FMath::Max(TextWidth,FMath::CeilToInt(Font->Width(Line)));
        const int32 Width=FMath::Clamp(TextWidth+Left+Right+8,16,MaxWidth);
        const int32 Height=FMath::Min(int32(Size.Y),Font->Lines(Text,FMath::Max(1,Width-Left-Right-8)).Num()*int32(Font->Height)+Top+Bottom+8);
        if(Point.X+Width>Size.X)Point.X=Mouse.X-Width-12;
        if(Point.Y+Height>Size.Y)Point.Y=Mouse.Y-Height-12;
        const FIntPoint Origin(FMath::Clamp(int32(Point.X),0,FMath::Max(0,int32(Size.X)-Width)),
                               FMath::Clamp(int32(Point.Y),0,FMath::Max(0,int32(Size.Y)-Height)));
        Native.Template(0x22000005,Tooltip,FIntRect(Origin,Origin+FIntPoint(Width,Height)),View);
        for(int32 I=Start;I<Native.Nodes.Num();++I)if(Native.Nodes[I].Id==TooltipText)
        {
            auto& N=Native.Nodes[I];N.Text=Text;
            N.Rect.Min+=FIntPoint(4,4);N.Rect.Max-=FIntPoint(4,4);N.Clip=N.Rect;
        }
    };
    const bool DraggingItem=!DragItem.IsEmpty() && FVector2D::Distance(Mouse,ItemPressPoint)>6;
    if(auto* Net=Mode->Network.Get())
    {
        auto NameColor=[&](const FString& Id){
            const auto Contacts=Net->RadarContacts();
            const auto* C=Contacts.FindByPredicate([&](const auto& V){return V.Id==Id;});
            return C?AC2Radar::Resolve(MapUI.RadarData.Look(C->Entity),C->Health,C->Shape,C->Selectable,C->Color).Color:FLinearColor::White;
        };
        if(!DraggingItem && Net->AwaitingItemTarget() && !OwnsPointer(Mouse))
            BuildHint(TEXT("Click the target for this item. Right-click to cancel."),Mouse+FVector2D(18,22));
        else if(!DraggingItem && !HoverObject.IsEmpty() && HoverObject!=Net->TargetId && !WorldNameRects.Contains(HoverObject))DrawWorldLabel(Net->ObjectName(HoverObject),Mouse+FVector2D(18,22),false,NameColor(HoverObject));
    }
    if (DraggingItem)
    {
        if(const auto* Profile=Mode->Characters.Active())
            if(const auto* Item=Profile->Items.FindByPredicate([&](const auto& I){return I.NetworkId==DragItem;}))
                if(const auto* Definition=Mode->CharacterCatalog.Items.Find(Item->Definition))
                    DrawWorldLabel(Definition->Name,Mouse+FVector2D(20,22));
        return;
    }
    if(!Mode->Network && HoverMob.IsValid())DrawWorldLabel(HoverMob->DisplayName,Mouse+FVector2D(18,22),false,AC2Radar::DefaultLook(AC2Radar::Monsters).Color);
    if(OwnsPointer(Mouse))for(const auto& Hint:Hints)
    {
        // Disabled native controls have no action hitbox, but still explain why
        // they are disabled. Keep that tooltip separate from click eligibility.
        FSlateRect Rect;
        if(const auto* Hit=Buttons.Find(Hint.Key))Rect=*Hit;
        else if(const auto* N=Native.Find(*Hint.Key.ToString()))Rect=FSlateRect(N->Clip.Min.X,N->Clip.Min.Y,N->Clip.Max.X,N->Clip.Max.Y);
        else continue;
        if(AllowsPanelButton(Hint.Key,Mouse) && Mouse.X>=Rect.Left && Mouse.X<Rect.Right && Mouse.Y>=Rect.Top && Mouse.Y<Rect.Bottom)
        {BuildHint(Hint.Value,Mouse+FVector2D(18,22));break;}
    }
}
