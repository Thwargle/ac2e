#pragma once
#include "CoreMinimal.h"

// The object owns the tracks. Rebuilding the visual on an equipment change
// must not restart an interpolation or transfer it to another incarnation.
struct FAC2NetworkSliders
{
    static constexpr double Epsilon = .0002;
    static float Initial(uint32 Id)
    {
        switch (Id)
        {
        case 0x4000000a: case 0x40000015: case 0x40000016:
        case 0x40000017: case 0x40000018: case 0x4000001a: return 1.f;
        default: return 0.f;
        }
    }
    struct FTrack
    {
        double Current, Desired, Velocity;
        void Advance(double Delta)
        {
            if (!Velocity || Delta <= 0.) return;
            Current += Delta * Velocity;
            if ((Velocity > 0. && Current >= Desired) || (Velocity < 0. && Current <= Desired))
            {
                Current = Desired;
                Velocity = 0.;
            }
        }
    };
    TMap<uint32, FTrack> Tracks;
    float Value(uint32 Id, float Fallback) const
    {
        if (const auto* Track = Tracks.Find(Id)) return float(Track->Current);
        return Fallback;
    }
    void Move(uint32 Id, double Value, double Duration)
    {
        if (!Id || !FMath::IsFinite(Value) || !FMath::IsFinite(Duration)) return;
        auto* Track = Tracks.Find(Id);
        if (FMath::Abs(Value - (Track ? Track->Desired : Initial(Id))) < Epsilon) return;
        if (!Track) Track = &Tracks.Add(Id, FTrack{Initial(Id), Initial(Id), 0.});
        Track->Desired = Value;
        if (Duration < Epsilon) Track->Current = Value;
        Track->Velocity = Duration < Epsilon ? 0. : (Value - Track->Current) / Duration;
    }
    void Snapshot(const TMap<uint32, FVector2D>& Entries, const TMap<uint32, uint32>& Controllers)
    {
        // CPhysicsObj::set_description clears absent weenie-controlled
        // tracks. The rate in the snapshot is not a duration.
        for (auto& Pair : Tracks)
            if (Controllers.FindRef(Pair.Key) == 1 && !Entries.Contains(Pair.Key))
                Pair.Value = {0., 0., 0.};
        for (const auto& Pair : Entries)
        {
            const auto* Track = Tracks.Find(Pair.Key);
            const double Previous = Track ? Track->Desired : Initial(Pair.Key);
            const double Rate = Pair.Value.Y;
            Move(Pair.Key, Pair.Value.X, FMath::Abs(Rate) < Epsilon ? 0. :
                FMath::Abs((Previous - Pair.Value.X) / Rate));
        }
    }
    void Advance(double Delta)
    {
        if (Delta <= 0.) return;
        for (auto& Pair : Tracks) Pair.Value.Advance(Delta);
    }
};

// CPhysicsObj::AddTargetedImpulse (7148 004E33D0). All three axes
// contribute to falloff in metres. The additional lift is independent.
inline FVector AC2TargetedImpulse(const FVector& Feet, const FVector& Source, double Magnitude,
                                 bool Falloff, double Vertical)
{
    const FVector Away = (Feet - Source) * .01;
    const double Distance = Away.Size();
    FVector Velocity(0, 0, Vertical);
    if (Distance >= .0002)
        Velocity += (Away / Distance) * (Falloff ? Magnitude / Distance : Magnitude);
    return Velocity * 100.;
}
