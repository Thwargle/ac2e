#pragma once
#include "Engine/AssetUserData.h"
#include "TextureResource.h"
#include "AC2TextureDetail.generated.h"

class UTexture2D;

// The platform mip chain is transient. Keep dropped levels with its texture so
// Apply can restore the authored pixels without invalidating material bindings.
UCLASS(Transient)
class UAC2TextureDetail : public UAssetUserData
{
    GENERATED_BODY()
public:
    static void Attach(UTexture2D& Texture, TConstArrayView<int32> FirstMips);
    static void SetPreferences(int32 Detail, bool Trilinear, bool Anisotropic);

private:
    void Apply(UTexture2D& Texture, bool Creating);
    int32 FirstMip[5]{};
    TArray<FTexture2DMipMap> Dropped;
};
