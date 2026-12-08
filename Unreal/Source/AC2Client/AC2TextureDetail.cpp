#include "AC2TextureDetail.h"
#include "Engine/Texture2D.h"
#include "UObject/UObjectIterator.h"

namespace
{
int32 TextureDetail = 4;
bool UseTrilinear = true;
bool UseAnisotropic = true;
}

void UAC2TextureDetail::Attach(UTexture2D& Texture, TConstArrayView<int32> FirstMips)
{
    check(IsInGameThread() && FirstMips.Num() == 5);
    auto* Data = NewObject<UAC2TextureDetail>(&Texture);
    for (int32 I = 0; I < 5; ++I)
        Data->FirstMip[I] = FMath::Clamp(FirstMips[I], 0, Texture.GetPlatformData()->Mips.Num() - 1);
    Texture.AddAssetUserData(Data);
    Data->Apply(Texture, true);
}

void UAC2TextureDetail::SetPreferences(int32 Detail, bool Trilinear, bool Anisotropic)
{
    check(IsInGameThread());
    Detail = FMath::Clamp(Detail, 0, 4);
    if (TextureDetail == Detail && UseTrilinear == Trilinear && UseAnisotropic == Anisotropic)
        return;
    TextureDetail = Detail;
    UseTrilinear = Trilinear;
    UseAnisotropic = Anisotropic;
    for (TObjectIterator<UAC2TextureDetail> It; It; ++It)
        if (auto* Texture = Cast<UTexture2D>(It->GetOuter()))
            It->Apply(*Texture, false);
}

void UAC2TextureDetail::Apply(UTexture2D& Texture, bool Creating)
{
    // The two project groups select anisotropic filtering with linear/point
    // mip interpolation. Explicit UE filters cover the non-anisotropic pair.
    const TextureFilter Filter = UseAnisotropic ? TF_Default : UseTrilinear ? TF_Trilinear : TF_Bilinear;
    const TextureGroup Group = UseTrilinear ? TEXTUREGROUP_Project01 : TEXTUREGROUP_Project02;
    const int32 Target = FirstMip[TextureDetail];
    const bool Changed = Dropped.Num() != Target;
    if (!Creating && !Changed && Texture.Filter == Filter && Texture.LODGroup == Group)
        return;
    if (Changed && !Creating)
        Texture.ReleaseResource(); // waits for any pending read of mutable platform data
    Texture.Filter = Filter;
    Texture.LODGroup = Group;
    auto* Platform = Texture.GetPlatformData();
    while (Dropped.Num() < Target)
    {
        Dropped.Add(MoveTemp(Platform->Mips[0]));
        Platform->Mips.RemoveAt(0);
    }
    while (Dropped.Num() > Target)
        Platform->Mips.Insert(new FTexture2DMipMap(Dropped.Pop(EAllowShrinking::No)), 0);
    Platform->SizeX = Platform->Mips[0].SizeX;
    Platform->SizeY = Platform->Mips[0].SizeY;
    if (!Creating)
    {
        if (Changed) Texture.UpdateResource();
        else Texture.RefreshSamplerStates();
    }
}
