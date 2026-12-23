#pragma once
#include "CoreMinimal.h"

namespace AC2VR
{
enum class EWeapon : uint8 { None, Melee, Bow, Missile, Caster, Shield };
struct FWeapon
{
    EWeapon Kind=EWeapon::None;
    double Reach=0;
};
FWeapon Weapon(uint32 Implement,uint32 NativeMode);

// Only OpenXR tracking-space coordinates enter these filters. Camera yaw, character
// animation, room origin in the world, and forward speed must never add power.
struct FGrip
{
    FVector Position=FVector::ZeroVector;
    FQuat Rotation=FQuat::Identity;
    bool Tracked=false;
};
struct FStroke
{
    FVector Tip=FVector::ZeroVector,Hand=FVector::ZeroVector;
    FVector Start=FVector::ZeroVector,StartHand=FVector::ZeroVector;
    double Time=0,Rest=0;
    bool Valid=false,Used=false;
    bool Advance(FVector Position,FVector End,double Dt);
    void Contact(){Used=true;Rest=0;}
};
struct FDraw
{
    int32 Button=INDEX_NONE;
    double Initial=0,Separation=0,Elapsed=0;
    FVector Nock=FVector::ZeroVector,Bow=FVector::ZeroVector;
    bool Begin(int32 Key,FVector DrawHand,FVector Support);
    bool Update(FVector DrawHand,FVector Support,double Dt);
    double Power(int32 FullDraw) const;
    bool Ready(int32 FullDraw) const;
};
}
