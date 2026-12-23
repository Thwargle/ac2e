#pragma once

#include "AC2AssetReader.h"
#include "Components/SceneComponent.h"

// CameraFX::StreamPack 00577F80. The seven records in each reviewed
// archive use shake or packed screen color. Reject other track layouts.
struct FAC2CameraCue
{
    bool Shake=false,Flash=false,PlayerOnly=false;
    float Intensity=1,Period=1,Up=.01f,Down=.01f;
    FLinearColor Color=FLinearColor::Transparent;

    bool Decode(uint32 Id,TArray<uint8> Bytes)
    {
        *this=FAC2CameraCue{};
        FAC2AssetReader R(MoveTemp(Bytes));
        if(Id>>24!=0x55 || R.Word()!=Id)return false;
        const uint32 Mask=R.Word();
        if(R.Word() || (Mask&~0x2dc1u))return false;
        if(Mask&1)Shake=R.Word()!=0;
        if(Mask&0x40)Intensity=R.Float();
        if(Mask&0x80)Period=R.Float();
        if(Mask&0x100)Up=R.Float();
        if(Mask&0x2000)Down=R.Float();
        if(Mask&0x400)
        {
            Flash=R.Word()!=0;
            const uint32 Argb=R.Word();
            Color=FLinearColor(float((Argb>>16)&255),float((Argb>>8)&255),float(Argb&255),float(Argb>>24))/255.f;
        }
        if(Mask&0x800)PlayerOnly=R.Word()!=0;
        return R.End() && (Shake || Flash) && Period>0 && Period<=300 && Up>=0 && Down>=0 && Intensity>=0;
    }
    float Weight(float Age) const
    {
        if(Age<0 || Age>=Period)return 0;
        if(Age>Period-Down && Down>0)return (Period-Age)/Down;
        return Age<Up?Age/Up:1.f;
    }
};

// Updated once per simulation frame. Multiple views must not age the tracks.
struct FAC2CameraEffects
{
    struct FTrack
    {
        FAC2CameraCue Cue;
        TWeakObjectPtr<USceneComponent> Source;
        float Age;
    };
    TArray<FTrack> Tracks;
    FLinearColor Flash=FLinearColor::Transparent;
    FVector Offset=FVector::ZeroVector;
    FVector3f Seeds{FMath::FRand()*10,FMath::FRand()*10,FMath::FRand()*10};

    bool Start(FAC2CameraCue Cue,USceneComponent* Source,bool LocalPlayer,float Scalar)
    {
        if(!Source || (Cue.PlayerOnly && !LocalPlayer) || Tracks.Num()>=64 ||
           !FMath::IsFinite(Scalar) || Scalar<=0)return false;
        Cue.Intensity*=Scalar;
        Tracks.Add(FTrack{Cue,Source,0});
        return true;
    }

    // CameraFxManager::GetDistortion 00578A10 uses three octaves of fBm
    // (H=.5, lacunarity=2), 60 samples/s and a 3x vertical displacement.
    static float Noise(float X)
    {
        return FMath::PerlinNoise1D(X)+.70710678f*FMath::PerlinNoise1D(2*X)+.5f*FMath::PerlinNoise1D(4*X);
    }
    void Advance(float Delta,const FVector& Player)
    {
        Offset=FVector::ZeroVector;
        Flash=FLinearColor::Transparent;
        for(int32 I=Tracks.Num()-1;I>=0;--I)
        {
            auto& Track=Tracks[I];
            Track.Age+=Delta;
            const auto& Cue=Track.Cue;
            if(Track.Age>=Cue.Period || !Track.Source.IsValid())
            {
                Tracks.RemoveAtSwap(I);
                continue;
            }
            const float Value=Cue.Weight(Track.Age)*Cue.Intensity;
            if(Cue.Flash)Flash+=Cue.Color*Value;
            if(Cue.Shake)
            {
                const double Distance=FMath::Max(1.,FVector::Distance(Track.Source->GetComponentLocation(),Player)*.01);
                const float T=60*Track.Age;
                Offset+=FVector(Noise(T+Seeds.X),Noise(T+Seeds.Y),3*Noise(T+Seeds.Z))*(100.*Value/Distance);
            }
        }
        Flash=Flash.GetClamped();
    }
    void Reset()
    {
        Tracks.Reset();
        Flash=FLinearColor::Transparent;
        Offset=FVector::ZeroVector;
    }
};
