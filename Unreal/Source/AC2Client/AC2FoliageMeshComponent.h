#pragma once

#include "CoreMinimal.h"
#include "ProceduralMeshComponent.h"
#include "AC2FoliageMeshComponent.generated.h"

// AC2MaterialTemplates caps the strongest contact at 75 cm in XY and
// depresses the tip by at most one fifth of that distance in world space.
// Using a uniform scale based on a thin card can grow a 20 m batch to
// hundreds of metres and still fail to bound a zero-thickness axis.
UCLASS(Transient)
class UAC2FoliageMeshComponent final : public UProceduralMeshComponent
{
    GENERATED_BODY()
public:
    virtual FBoxSphereBounds CalcBounds(const FTransform& LocalToWorld) const override
    {
        FBoxSphereBounds Result = Super::CalcBounds(LocalToWorld);
        constexpr double Horizontal = 75., Vertical = Horizontal * .2;
        Result.BoxExtent += FVector(Horizontal, Horizontal, Vertical);
        Result.SphereRadius += FMath::Sqrt(Horizontal * Horizontal + Vertical * Vertical);
        return Result;
    }
};
