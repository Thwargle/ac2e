#include "AC2VRCombat.h"
#include "AC2VR.h"
#include "AC2VRPanel.h"
#include "AC2GameMode.h"
#include "AC2Explorer.h"
#include "AC2GameUI.h"
#include "Components/LineBatchComponent.h"
#include "GameFramework/SpringArmComponent.h"
#include "Engine/World.h"

using namespace AC2VR;

namespace AC2VR
{
// ImplementType (0xFA0, enum 23000003). Distances are controller reach in cm,
// never passed to the server. A skill's aggregate implement mask is not an item.
FWeapon Weapon(uint32 Mask,uint32 Mode)
{
    if(!Mask || !FMath::IsPowerOfTwo(Mask) || (Mask>0x200000 && Mask!=0x80000000))return {};
    if(Mask==0x10)return {EWeapon::Shield,32};
    if(Mask==4)return {EWeapon::Bow,65};
    // A Chuck shares the hammer bit; Celestrum and missile orbs have
    // counterparts with the same implement but a different combat mode.
    if(Mode==0x41000010 || Mode==0x41000015)return {EWeapon::Missile,45};
    if(Mode==0x41000011)return {EWeapon::Caster,55};
    switch(Mask)
    {
        case 1: case 0x200: case 0x80000000:return {EWeapon::Melee,14}; // fist, martial, natural
        case 2: case 0x20: case 0x100: case 0x20000:return {EWeapon::Melee,85}; // sword, axe, hammer, flail
        case 0x40:return {EWeapon::Melee,40}; // dagger
        case 0x400: case 0x80000:return {EWeapon::Melee,115}; // great sword, scythe
        case 0x80:return Mode==0x4100000a ? FWeapon{EWeapon::Melee,80}:FWeapon{EWeapon::Missile,50}; // gunblade
        case 0x800: case 0x1000: case 0x2000: case 0x4000: // alchemy, boulder, hive, turret kit
        case 0x10000: case 0x200000:return {EWeapon::Missile,35}; // jailai, orb
        case 0x8000:return {EWeapon::Missile,90}; // javelin
        case 8: case 0x40000:return {EWeapon::Caster,Mask==8?25.:90.}; // drum, stave
        case 0x100000:return Mode==0x4100000a || Mode==0x4100000f ?
            FWeapon{EWeapon::Melee,32}:FWeapon{EWeapon::Caster,35}; // hand weapon
        default:return {};
    }
}

bool FStroke::Advance(FVector Position,FVector End,double Dt)
{
    const double Distance=(End-Tip).Size();
    const bool Reset=!Valid || Dt<=0 || Dt>.1 || Distance>100 || (Position-Hand).Size()>75;
    if(Reset)
    {
        *this={};
        Start=Tip=End;StartHand=Hand=Position;Valid=true;
        return false;
    }
    Tip=End;Hand=Position;
    const double Speed=Distance/Dt;
    if(Speed<63 || Time+Dt>.25 || Used)
    {
        Rest=Speed<63?Rest+Dt:0;
        if(Rest>=.15)Used=false;
        Start=End;StartHand=Hand;Time=0;
        return false;
    }
    Rest=0;
    Time+=Dt;
    const double Travel=(End-Start).Size();
    return Time>=.04 && Speed>=140 && Travel>=FMath::Max(18.,Time*140.) && (Hand-StartHand).Size()>=5;
}

bool FDraw::Begin(int32 Key,FVector DrawHand,FVector Support)
{
    if(Button!=INDEX_NONE || (Support-DrawHand).Size()>30)return false;
    Button=Key;Nock=DrawHand;Bow=Support;Initial=Separation=(Bow-Nock).Size();Elapsed=0;
    return true;
}
bool FDraw::Update(FVector DrawHand,FVector Support,double Dt)
{
    if(Button==INDEX_NONE || Dt<=0 || Dt>.1 || (DrawHand-Nock).Size()>50 ||
       (Support-Bow).Size()>50 || (Support-DrawHand).Size()>180)
    {
        *this={};return false;
    }
    Elapsed+=Dt;Nock=DrawHand;Bow=Support;Separation=(Bow-Nock).Size();
    return true;
}
double FDraw::Power(int32 FullDraw) const
{
    return FMath::Clamp((Separation-Initial)/(FullDraw-Initial),0.,1.);
}
bool FDraw::Ready(int32 FullDraw) const
{
    return Button!=INDEX_NONE && Elapsed>=.12 && Separation>=Initial+FMath::Min(20.,(FullDraw-Initial)*.75)
        && Separation>=FullDraw*.5;
}
}

FTransform FAC2VR::WeaponFrame() const
{
    const auto* P=Player.Get();
    if(!P->bThirdPerson)return Base->GetComponentTransform();
    // Third-person vantages move the camera metres behind or above the player.
    // Reach remains anchored to the avatar, never to the orbiting spectator.
    const FQuat Yaw=FRotator(0,PC->GetControlRotation().Yaw,0).Quaternion();
    return FTransform(Yaw,P->Boom->GetComponentLocation()+Yaw.RotateVector(Base->GetRelativeLocation()));
}

bool FAC2VR::CanFight() const
{
    const auto* P=Player.Get();
    const auto* N=Mode?Mode->Network.Get():nullptr;
    return Settings.Motion && WasActive && HadPose && P && Base.IsValid() && !P->bDead && !P->IsHeld() &&
        N && N->IsWorld() && !N->Dead && N->Combat && N->RequestedCombat() && N->InventoryKnown &&
        !N->AwaitingItemTarget() && Drag==INDEX_NONE && !Blocked();
}

bool FAC2VR::CheckEquipment()
{
    const auto& N=*Mode->Network;
    const auto ModeId=Player->GetNativeMode();
    bool Changed=false;
    for(int I=0;I<2;++I)
    {
        const uint32 Slot=I?0x80:0x40;
        const auto* Id=N.WornSlots.FindKey(Slot);
        const FString Item=Id?*Id:FString();
        const uint32 Mask=N.HeldImplement(Slot).Get(0);
        // An empty off hand isn't a second weapon. A held non-weapon can
        // also report the empty bit. Neither should arm a second attack.
        const auto W=AC2VR::Weapon((I && !Id) || (Id && Mask==1)?0:Mask,I?0x4100000a:ModeId);
        if(Equipped[I]!=Item || Weapon[I].Kind!=W.Kind || Weapon[I].Reach!=W.Reach)
        {
            Shape[I]={};
            Changed=true;
        }
        Equipped[I]=Item;Weapon[I]=W;
        if(!Item.IsEmpty())FitWeapon(I);
    }
    if(Changed)
    {
        CancelWeapons();
        Spell=0;
    }
    return !Changed;
}

double FAC2VR::Reach(int Slot) const
{
    return Shape[Slot].Actor.IsValid() && Shape[Slot].Reach>0?Shape[Slot].Reach:Weapon[Slot].Reach;
}

void FAC2VR::FitWeapon(int Slot)
{
    const auto* Found=Mode->Network->Objects.Find(Equipped[Slot]);
    if(!Found || !(*Found)->Actor.IsValid() || (*Found)->Parent!=Mode->Network->PlayerId)return;
    const auto& Obj=**Found;
    auto& Fit=Shape[Slot];
    if(Fit.Actor==Obj.Actor)return;
    const auto Box=Obj.Actor->CalculateComponentsBoundingBoxInLocalSpace(false);
    if(!Box.IsValid || !Player->HeldGrip(Obj.Holding,Fit.Handle))return;
    const FVector Scale=(Obj.Scale*Obj.EntityScale).GetAbs();
    const FVector Extent=Box.GetExtent()*Scale;
    const auto Axis=Extent.X>=Extent.Y && Extent.X>=Extent.Z?FVector::ForwardVector:
        (Extent.Y>=Extent.Z?FVector::RightVector:FVector::UpVector);
    const double Offset=FVector::DotProduct((Box.GetCenter()-Fit.Handle)*Scale,Axis);
    const bool Bow=Weapon[Slot].Kind==EWeapon::Bow;
    const double Length=Extent.GetMax()+(Bow?0:FMath::Abs(Offset));
    // Particle bounds and helper geometry can be larger than the weapon.
    if(Length>=8 && Length<=160)Fit.Reach=Length;
    Fit.Actor=Obj.Actor;
    if(Weapon[Slot].Kind==EWeapon::Shield)
    {
        // Present the broad face across the support arm.
        const auto Normal=Extent.X<=Extent.Y && Extent.X<=Extent.Z?FVector::ForwardVector:
            (Extent.Y<=Extent.Z?FVector::RightVector:FVector::UpVector);
        Fit.Alignment=FQuat::FindBetweenNormals(Normal,FVector::ForwardVector);
    }
    else Fit.Alignment=FQuat::FindBetweenNormals(Offset<0?-Axis:Axis,Bow?FVector::UpVector:FVector::ForwardVector);
    Stroke[Slot]={};
}

void FAC2VR::CancelWeapons()
{
    Stroke[0]={};Stroke[1]={};
    Draw={};ThrowButton=INDEX_NONE;HoldTime=0;
    if(auto* Lines=Cues.Get())Lines->Flush();
    if(Mode && Mode->Network)Mode->Network->StopMotionAttack();
}

void FAC2VR::Message(const FString& Line)
{
    Feedback=Line;
    MessageUntil=FPlatformTime::Seconds()+1.15;
}

TArray<uint32> FAC2VR::SpellList(bool BarOnly) const
{
    TArray<uint32> Choices;
    if(!Mode || !Mode->Network || !HUD || !HUD->GameUI)return Choices;
    auto& UI=*HUD->GameUI;
    const auto& N=*Mode->Network;
    const auto Main=N.HeldImplement(0x40),Other=N.HeldImplement(0x80);
    if(!Main || !Other)return Choices;
    auto Include=[&](uint32 Skill)
    {
        if(!Skill || Choices.Contains(Skill) || !UI.ShortcutAllowed(Skill))return;
        const auto& Info=UI.SkillData.Get(Skill);
        if(!Info.Valid || !Info.HasImplements || Info.Name.IsEmpty())return;
        if(FAC2SkillData::Holds(Info.Weapons,Main).Get(false) &&
           FAC2SkillData::Holds(Info.LeftWeapons,Other).Get(false))Choices.Add(Skill);
    };
    for(int I=0;I<10;++I)
    {
        const int Slot=FAC2ShortcutGrid::Index(UI.ShortcutTopRow,I,UI.ShortcutRows);
        if(Slot!=INDEX_NONE)Include(UI.Shortcuts[Slot].Skill);
    }
    if(!BarOnly && Choices.IsEmpty())
        for(const auto& S:N.Skills)if(S.Trained)Include(S.Id);
    return Choices;
}

void FAC2VR::CycleSpell(int Step)
{
    const auto Choices=SpellList();
    if(Choices.IsEmpty()){Spell=0;Message(TEXT("No compatible trained spells"));return;}
    const int At=Choices.IndexOfByKey(Spell);
    Spell=Choices[At==INDEX_NONE?(Step<0?Choices.Num()-1:0):(At+Step+Choices.Num())%Choices.Num()];
    Message(HUD->GameUI->SkillData.Get(Spell).Name);
}

bool FAC2VR::TriggerWeapon(int32 Button,int32 Index) const
{
    if(Index!=(Settings.Left?0:1))return false;
    const bool Trigger=(Button==LeftTrigger || Button==RightTrigger) && Held[Button]=="Select";
    const bool GripButton=(Button==LeftGrip || Button==RightGrip) && Held[Button]==Controls[Button].Default;
    switch(Weapon[0].Kind)
    {
        case EWeapon::Bow:return Trigger || GripButton;
        case EWeapon::Missile:case EWeapon::Caster:return Trigger;
        default:return false;
    }
}

void FAC2VR::WeaponButton(int32 Button,bool Down)
{
    const int I=Settings.Left?0:1;
    if(!CanFight() || !CheckEquipment() || !Grip[I].Tracked){CancelWeapons();return;}
    const auto Kind=Weapon[0].Kind;
    if(Kind==EWeapon::Bow)
    {
        if(!Grip[1-I].Tracked){CancelWeapons();Message(TEXT("Track both hands"));return;}
        if(Down)
        {
            if(Draw.Button==INDEX_NONE && ((Grip[I].Position-Grip[1-I].Position).Size()>Settings.DrawLength-12 ||
               !Draw.Begin(Button,Grip[I].Position,Grip[1-I].Position)))
                Message(TEXT("Bring your draw hand to the bow"));
        }
        else if(Draw.Button==Button)
        {
            const auto Shot=Draw;Draw={};
            if(!Shot.Ready(Settings.DrawLength)){Message(TEXT("Draw farther before releasing"));return;}
            Fire(Shot.Bow,(Shot.Bow-Shot.Nock).GetSafeNormal(),false);
        }
    }
    else if(Kind==EWeapon::Missile)
    {
        if(Down && ThrowButton==INDEX_NONE && Aim[I].Tracked){ThrowButton=Button;HoldTime=0;}
        else if(!Down && ThrowButton==Button)
        {
            ThrowButton=INDEX_NONE;
            if(HoldTime>=.08 && Aim[I].Tracked)Fire(Grip[I].Position,Aim[I].Direction,false);
        }
    }
    else if(Kind==EWeapon::Caster && Down && Aim[I].Tracked)
        Fire(Grip[I].Position,Aim[I].Direction,true);
}

void FAC2VR::Strike(const FString& Target,bool Basic)
{
    auto& N=*Mode->Network;
    // The IPC write precedes skill_requested. Latch it synchronously so
    // switching spells or hands cannot race the request counter.
    if(!N.MotionTarget.IsEmpty() || N.MotionSkill || !N.PendingSkills.IsEmpty())
    {Message(TEXT("Action in progress"));return;}
    const auto* Found=N.Objects.Find(Target);
    const bool Hostile=Basic || HUD->GameUI->SkillData.Get(Spell).Harmful;
    if(Hostile)
    {
        if(!Found || !N.Targetable(Target,**Found)){Message(TEXT("Aim at a creature"));return;}
        const auto& Obj=**Found;
        const uint32 Category=N.SelectionLook(Obj.Entity).Category;
        if(Obj.Dead || Obj.CorpseName || Obj.Health==0 ||
            (Obj.SelectionVitals && Obj.SelectionVitals->MaxHealth>0 && Obj.SelectionVitals->Health<=0) ||
            (!Obj.Summoner.IsEmpty() && Obj.Summoner!=TEXT("0")) ||
            N.Fellows.ContainsByPredicate([&](const auto& F){return F.Id==Target;}) ||
            (!(Category&AC2Radar::Monsters) && !(Category==0 && Obj.SelectionVitals.IsSet()) &&
             !((Category&AC2Radar::Players) && Target==N.TargetId)))
        {Message(TEXT("No hostile target"));return;}
        if(Target!=N.TargetId && !N.SelectTarget(Target))return;
    }
    else if(Found && (N.SelectionLook((*Found)->Entity).Category&AC2Radar::Players))
        N.SelectTarget(Target);

    // Replicate the avatar's facing with the normal physics packet. Never
    // rotate the view, teleport the capsule or transmit tracking-space poses.
    if(Hostile && (*Found)->Actor.IsValid())
    {
        auto* Body=Player.Get();
        const FVector To=(*Found)->Actor->GetActorLocation()-Body->GetActorLocation();
        if(!To.IsNearlyZero() && To.SizeSquared2D()>1.)
        {
            Body->SetActorRotation(FRotator(0,To.Rotation().Yaw,0));
            N.SendMovement();
        }
    }
    N.MotionDeadline=N.Time+8.; // Missing server response watchdog, never a cooldown.
    if(Basic)
    {
        N.MotionTarget=Target;
        N.SendAttack();
        Message(Weapon[0].Kind==EWeapon::Melee?TEXT("Swing"):TEXT("Released"));
    }
    else
    {
        N.MotionSkill=Spell;
        const auto* Profile=Mode->Characters.Active();
        if(Hostile && Profile && Spell==FAC2SkillData::Starter(Profile->Race,2))
            N.MotionTarget=Target; // Starter casts also start auto-attack on AC2E.
        N.CastSkill(Spell);
        Message(HUD->GameUI->SkillData.Get(Spell).Name);
    }
}

void FAC2VR::Fire(FVector Origin,FVector Direction,bool Magic)
{
    auto& N=*Mode->Network;
    if(Magic)
    {
        const auto Choices=SpellList();
        if(!Choices.Contains(Spell))
        {
            if(Spell || Choices.IsEmpty())
            {
                Spell=0;Message(TEXT("Choose a compatible spell"));return;
            }
            Spell=Choices[0];
        }
        const auto& Info=HUD->GameUI->SkillData.Get(Spell);
        const auto Now=N.ServerTime();
        if(!Now){Message(TEXT("Waiting for server clock"));return;}
        if(N.SkillBusy(Spell) || N.SkillCooldown(Spell,Info,*Now).Remaining(*Now)>0)
        {Message(TEXT("Spell is recovering"));return;}
    }
    const auto Frame=WeaponFrame();
    if(!ClearPath(Frame,Origin))return;
    // Native AC2 attack and cast packets carry a target IID, never a client
    // trajectory, velocity, partial damage multiplier or ammunition count.
    Strike(N.WorldTargetAtRay(Frame.TransformPosition(Origin),Frame.TransformVectorNoScale(Direction)),!Magic);
}

bool FAC2VR::ClearPath(const FTransform& Frame,FVector To) const
{
    FHitResult Hit;
    return !Mode->GetWorld()->LineTraceSingleByObjectType(Hit,Frame.TransformPosition(Head),Frame.TransformPosition(To),
        FCollisionObjectQueryParams(ECC_WorldStatic),FCollisionQueryParams(SCENE_QUERY_STAT(AC2VRReach),true,Player.Get()));
}

FVector FAC2VR::Direction(int I) const
{
    return Aim[I].Tracked?Aim[I].Direction:Grip[I].Rotation.GetForwardVector();
}

void FAC2VR::TickWeapons(double Delta)
{
    auto* N=Mode?Mode->Network.Get():nullptr;
    if(N)N->MotionCombat=Settings.Motion && !Preview;
    if(auto* Lines=Cues.Get())Lines->Flush();
    if(!N || !N->IsWorld() || !Player.IsValid() || !Settings.Motion)
    {
        CancelWeapons();Spell=0;return;
    }
    CheckEquipment();
    const int Primary=Settings.Left?0:1;
    const int Other=1-Primary;
    const auto Kind=Weapon[0].Kind;
    if(!CanFight() || Delta<=0 || Delta>.1 || !Grip[Primary].Tracked ||
       (Kind==EWeapon::Bow && !Grip[Other].Tracked))
    {CancelWeapons();return;}
    const FTransform Frame=WeaponFrame();
    if(!Cues.IsValid() || Cues->GetOwner()!=Player.Get())
    {
        if(Cues.IsValid())Cues->DestroyComponent();
        auto* Lines=NewObject<ULineBatchComponent>(Player.Get());
        Lines->SetCollisionEnabled(ECollisionEnabled::NoCollision);
        Lines->SetCastShadow(false);
        Lines->RegisterComponent();
        Cues=Lines;
    }
    auto Line=[&](FVector From,FVector To,FLinearColor Color,float WidthCm)
    {
        Cues->DrawLine(Frame.TransformPosition(From),Frame.TransformPosition(To),Color,SDPG_World,WidthCm,-1);
    };
    const FLinearColor Gold(1,.69f,.23f),Blue(.21f,.77f,1.f);
    if(Kind==EWeapon::Bow)
    {
        const auto Bow=Grip[Other].Position;
        const bool Drawing=Draw.Button!=INDEX_NONE && Draw.Update(Grip[Primary].Position,Bow,Delta);
        const FVector Forward=Drawing && Draw.Separation>10?(Bow-Draw.Nock).GetSafeNormal():Direction(Other);
        const FVector Up=FRotationMatrix::MakeFromXZ(Forward,Grip[Other].Rotation.GetUpVector()).GetUnitAxis(EAxis::Z);
        const FVector Back=Drawing?Draw.Nock:Bow-Forward*16;
        const auto Tint=Draw.Ready(Settings.DrawLength)?Gold:FLinearColor(.66f,.6f,.44f);
        for(double Side:{-1.,1.})Line(Bow+Up*Side*Reach(0)-Forward*16,Back,Tint,.32f);
        const auto Tip=Back+Forward*(Settings.DrawLength+14.);
        Line(Back,Tip,Tint,.65f);
        Line(Tip,Tip-Forward*5,Gold,1.4f);
        return;
    }
    if(Kind==EWeapon::Missile || Kind==EWeapon::Caster)
    {
        if(!Aim[Primary].Tracked){ThrowButton=INDEX_NONE;return;}
        if(ThrowButton!=INDEX_NONE)HoldTime+=Delta;
        if(ThrowButton!=INDEX_NONE || Kind==EWeapon::Caster)
        {
            const auto Point=Grip[Primary].Position+Direction(Primary)*Reach(0);
            Line(Point,Point+Direction(Primary)*45,Kind==EWeapon::Caster?Blue:Gold,.32f);
        }
        return;
    }
    for(int Slot=0;Slot<2;++Slot)
    {
        const int I=Slot?Other:Primary;
        auto& Swing=Stroke[Slot];
        const auto& Ray=Aim[I];
        if(Weapon[Slot].Kind!=EWeapon::Melee || !Grip[I].Tracked || !Ray.Tracked ||
           (Ray.OnPanel && (Panel->Covers(Ray.Pixel) || HUD->GameUI->OwnsPointer(Ray.Pixel-FVector2D(0,Top)))))
        {Swing={};continue;}
        const FVector HandAt=Grip[I].Position;
        const FVector End=HandAt+Direction(I)*Reach(Slot);
        const FVector LastEnd=Swing.Tip,LastHand=Swing.Hand;
        if(Equipped[Slot].IsEmpty() || Player->bThirdPerson)Line(HandAt,End,Gold,.65f);
        if(!Swing.Advance(HandAt,End,Delta) || !ClearPath(Frame,HandAt))continue;
        // Sweep the blade between samples as well as along its shaft. Never
        // extend the ordinary 150 m pointer ray past the end of this weapon.
        auto Segment=[&](FVector Start,FVector Finish)
        {
            const auto V=Finish-Start;
            return N->WorldTargetAtRay(Frame.TransformPosition(Start),Frame.TransformVectorNoScale(V),nullptr,V.Size());
        };
        auto Id=Segment(HandAt,End);
        if(Id.IsEmpty() && ClearPath(Frame,LastEnd))Id=Segment(LastEnd,End);
        if(Id.IsEmpty())
        {
            const FVector Mid=(LastEnd+LastHand)*.5;
            if(ClearPath(Frame,Mid))Id=Segment(Mid,(End+HandAt)*.5);
        }
        if(Id.IsEmpty())continue;
        Swing.Contact();
        Strike(Id);
    }
}

bool FAC2VR::PoseWeapon(const FString& Id,FVector Scale,FTransform& Socket) const
{
    if(!Player.IsValid() || Player->bThirdPerson || !Base.IsValid() || !Gameplay() ||
        !WasActive || !HadPose || Mode->Network->Dead)return false;
    const int Slot=Equipped[0]==Id?0:Equipped[1]==Id?1:-1;
    if(Slot<0 || Weapon[Slot].Kind==EWeapon::None)return false;
    const bool Bow=Weapon[Slot].Kind==EWeapon::Bow;
    const int I=(Settings.Left?0:1) ^ (Bow || Slot);
    if(!Grip[I].Tracked)return false;
    const auto& Fit=Shape[Slot];
    if(!Fit.Actor.IsValid())return false;
    const FTransform Frame=WeaponFrame();
    const FVector Point=Grip[I].Position;
    const FVector Forward=Bow && Draw.Button!=INDEX_NONE && Draw.Separation>10 ?
        (Draw.Bow-Draw.Nock).GetSafeNormal():Direction(I);
    const FVector Up=Grip[I].Rotation.GetUpVector();
    const auto Rotation=FRotationMatrix::MakeFromXZ(Forward,Up).ToQuat();
    // Use the native holding location as the pivot so avatar scale and
    // wind-up animation cannot pull the shaft off the tracked controller.
    const FQuat Orientation=Rotation*Fit.Alignment;
    Socket=FTransform(Orientation,Point-Orientation.RotateVector(Fit.Handle*Scale),Scale)*Frame;
    return true;
}

FString FAC2VR::WeaponStatus() const
{
    if(!CanFight())return {};
    if(MessageUntil>FPlatformTime::Seconds())return Feedback;
    switch(Weapon[0].Kind)
    {
        case EWeapon::Melee:return TEXT("Swing through your target");
        case EWeapon::Bow:return Draw.Button==INDEX_NONE?TEXT("Bow   -   Bring hands together to nock"):
            FString::Printf(TEXT("Draw   %d%%   %s"),FMath::RoundToInt32(Draw.Power(Settings.DrawLength)*100),
                Draw.Ready(Settings.DrawLength)?TEXT("Release"):TEXT("Pull back"));
        case EWeapon::Caster:return Spell?HUD->GameUI->SkillData.Get(Spell).Name:TEXT("A / B   -   Choose a spell");
        case EWeapon::Missile:return ThrowButton==INDEX_NONE?TEXT("Hold trigger to aim"):TEXT("Release to fire");
        default:return {};
    }
}
