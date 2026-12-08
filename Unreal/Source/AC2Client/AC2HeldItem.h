#pragma once
#include "CoreMinimal.h"

// Scale the animated hand with the avatar. The distance between the weapon's
// model origin and the point on its shaft held by that hand scales with the item.
inline FTransform AC2HeldItemTransform(const FTransform& Socket,const FVector& GripOrigin,
    const FTransform& BodyToWorld,const FVector& ItemScale) {
    const FQuat Rotation=BodyToWorld.GetRotation()*Socket.GetRotation();
    const FVector GripInItem=Socket.InverseTransformPosition(GripOrigin);
    const FVector WorldOrigin=BodyToWorld.TransformPosition(GripOrigin)-Rotation.RotateVector(GripInItem*ItemScale);
    return FTransform(Rotation,WorldOrigin,ItemScale);
}
