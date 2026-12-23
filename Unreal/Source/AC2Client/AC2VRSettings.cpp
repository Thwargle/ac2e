#include "AC2VR.h"
#include "Misc/ConfigCacheIni.h"

namespace AC2VR
{
const FControl Controls[Count]={
    {TEXT("Left_X_Click"),TEXT("X"),TEXT("Inventory")},
    {TEXT("Left_Y_Click"),TEXT("Y"),TEXT("Combat")},
    {TEXT("Right_A_Click"),TEXT("A"),TEXT("Use")},
    {TEXT("Right_B_Click"),TEXT("B"),TEXT("Back")},
    {TEXT("Left_Thumbstick_Click"),TEXT("Left stick"),TEXT("Menu")},
    {TEXT("Right_Thumbstick_Click"),TEXT("Right stick"),TEXT("Jump")},
    {TEXT("Left_Grip_Click"),TEXT("Left grip"),TEXT("Target")},
    {TEXT("Right_Grip_Click"),TEXT("Right grip"),TEXT("Inspect")},
    {TEXT("Left_Trigger_Click"),TEXT("Left trigger"),TEXT("Select")},
    {TEXT("Right_Trigger_Click"),TEXT("Right trigger"),TEXT("Select")},
    {TEXT("Left_Menu_Click"),TEXT("Menu"),TEXT("Menu")}
};
const TArray<FCommand>& Commands()
{
    static const auto List=[] {
        TArray<FCommand> Result={
            {"Select",TEXT("Point / use")},{"Use",TEXT("Use target")},{"Back",TEXT("Back")},
            {"Target",TEXT("Next target")},{"Inspect",TEXT("Inspect")},{"Combat",TEXT("Combat")},
            {"Jump",TEXT("Jump")},{"AutoRun",TEXT("Autorun")},{"Walk",TEXT("Run / walk")},
            {"Menu",TEXT("VR menu")},{"Center",TEXT("Recenter")},{"View",TEXT("Camera")},
            {"Shoulder",TEXT("Shoulder")},{"Self",TEXT("Look at self")},{"Swing",TEXT("Swing left")},
            {"Ground",TEXT("Look at ground")},{"Overhead",TEXT("Overhead map")},{"Third",TEXT("Third person")},
            {"First",TEXT("First person")},{"ZoomIn",TEXT("Zoom in")},{"ZoomOut",TEXT("Zoom out")},{"Inventory",TEXT("Inventory")},
            {"Stats",TEXT("Examine")},{"Skills",TEXT("Skills")},{"Quests",TEXT("Quests")},
            {"Social",TEXT("Social")},{"Map",TEXT("Map")},{"Options",TEXT("Options")},
            {"Chat",TEXT("Chat")},{"Keyboard",TEXT("Keyboard")},{"Shortcuts",TEXT("Shortcuts")},
            {"Weapon",TEXT("Draw / cast")},{"Motion",TEXT("Motion combat")},{"Weapons",TEXT("Weapons")},
            {"SpellNext",TEXT("Next spell")},{"SpellPrev",TEXT("Previous spell")},
            {"ShortcutUp",TEXT("Previous bar")},{"ShortcutDown",TEXT("Next bar")},{NAME_None,TEXT("Unbound")}
        };
        for(int32 I=1;I<=10;++I)
            Result.Add({FName(*FString::Printf(TEXT("Slot%d"),I)),FString::Printf(TEXT("Slot %d"),I)});
        return Result;
    }();
    return List;
}

static constexpr auto Section=TEXT("AC2.VR");
FSettings::FSettings()
{
    for(int32 I=0;I<Count;++I) Actions[I]=Controls[I].Default;
}
void FSettings::Load(const FString& Ini)
{
    *this=FSettings();
    for(int32 I=0;I<Menu;++I)
    {
        FString Raw;
        if(GConfig->GetString(Section,Controls[I].Key,Raw,Ini))
            if(const auto* Match=Commands().FindByPredicate([&](const auto& C){return C.Id.ToString()==Raw;}))
                Actions[I]=Match->Id;
    }
    GConfig->GetBool(Section,TEXT("MotionCombat"),Motion,Ini);
    GConfig->GetInt(Section,TEXT("DrawLength"),DrawLength,Ini);
    DrawLength=FMath::Clamp(DrawLength,35,85);
    GConfig->GetBool(Section,TEXT("LeftHand"),Left,Ini);
    GConfig->GetBool(Section,TEXT("SmoothTurn"),Smooth,Ini);
    GConfig->GetBool(Section,TEXT("SwapSticks"),Swap,Ini);
    GConfig->GetBool(Section,TEXT("HeadRelative"),Head,Ini);
    GConfig->GetBool(Section,TEXT("Walk"),Walk,Ini);
    GConfig->GetBool(Section,TEXT("FirstPerson"),First,Ini);
    GConfig->GetInt(Section,TEXT("PanelSize"),Size,Ini);
    GConfig->GetInt(Section,TEXT("Speed"),Speed,Ini);
    Speed=FMath::Clamp(Speed,1,4);
    Size=FMath::Clamp(Size,0,3);
}
void FSettings::Save(const FString& Ini) const
{
    for(int32 I=0;I<Menu;++I) GConfig->SetString(Section,Controls[I].Key,*Actions[I].ToString(),Ini);
    GConfig->SetBool(Section,TEXT("MotionCombat"),Motion,Ini);
    GConfig->SetInt(Section,TEXT("DrawLength"),DrawLength,Ini);
    GConfig->SetBool(Section,TEXT("LeftHand"),Left,Ini);
    GConfig->SetBool(Section,TEXT("SmoothTurn"),Smooth,Ini);
    GConfig->SetBool(Section,TEXT("SwapSticks"),Swap,Ini);
    GConfig->SetBool(Section,TEXT("HeadRelative"),Head,Ini);
    GConfig->SetBool(Section,TEXT("Walk"),Walk,Ini);
    GConfig->SetBool(Section,TEXT("FirstPerson"),First,Ini);
    GConfig->SetInt(Section,TEXT("PanelSize"),Size,Ini);
    GConfig->SetInt(Section,TEXT("Speed"),Speed,Ini);
    GConfig->Flush(false,Ini);
}
void FSettings::Cycle(int32 Button,int32 Step)
{
    if(Button<0 || Button>=Menu)return; // Always reserve Menu for recovery.
    const int32 At=Commands().IndexOfByPredicate([&](const auto& C){return C.Id==Actions[Button];});
    const int32 N=Commands().Num();
    Actions[Button]=Commands()[(At+N+Step%N)%N].Id;
}
FVector2D FSettings::Dimensions() const
{
    return FVector2D(Width,Height)*(.11+.02*Size);
}

double FTurn::Step(double Axis,double Seconds,bool Smooth)
{
    if(FMath::Abs(Axis)<.35)Armed=true;
    if(Smooth)return FMath::Sign(Axis)*FMath::Max(0.,FMath::Abs(Axis)-.2)*100.*FMath::Min(.05,Seconds);
    if(!Armed || FMath::Abs(Axis)<.7)return 0;
    Armed=false;
    return Axis>0?30.:-30.;
}

FVector2D Stick(FVector2D Raw)
{
    const double Len=Raw.Size();
    return Len<=.18 ? FVector2D::ZeroVector : Raw*(FMath::Min((Len-.18)/.82,1.)/Len);
}

bool FButtonState::Update(bool FromAxis,float Value)
{
    if(FromAxis)Analog=Value>=(Analog?.35f:.65f);
    else Digital=Value>0;
    if(Down==(Digital || Analog))return false;
    Down=!Down;
    return true;
}

bool Project(const FTransform& Panel,FVector2D Dimensions,FVector Origin,FVector Ray,FVector2D& Pixel)
{
    const FVector O=Panel.InverseTransformPosition(Origin);
    const FVector D=Panel.InverseTransformVectorNoScale(Ray);
    if(D.X<=.001 || O.X>=0)return false;
    const FVector Hit=O-D*(O.X/D.X);
    Pixel=FVector2D(.5+Hit.Y/Dimensions.X,.5-Hit.Z/Dimensions.Y)*FVector2D(Width,Height);
    return Pixel.X>=0 && Pixel.Y>=0 && Pixel.X<Width && Pixel.Y<Height;
}
}
