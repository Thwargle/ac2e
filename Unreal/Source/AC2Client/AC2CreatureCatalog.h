#pragma once
#include "CoreMinimal.h"

struct FAC2CreaturePreview
{
    uint32 Visual;
    const TCHAR *Name;
    uint32 LegionsSourceEntity;
};
// Use the base VisualDesc shared by both DATs for named previews. Legions
// derivatives 1F00061B / 1F0004A9 are unrelated static objects on Icefire.
// Network spawns and explicit numeric previews keep their archive's exact ID.
inline constexpr FAC2CreaturePreview AC2CreaturePreviews[] = {
    {0x1f000036, TEXT("Drudge"), 0x4700053f},     {0x1f0001f0, TEXT("Shreth"), 0x47000f8b},
    {0x1f000030, TEXT("Reedshark"), 0x47000810},  {0x1f000031, TEXT("Beetle"), 0x4700088c},
    {0x1f000075, TEXT("Banderling"), 0x470007a4},
};
