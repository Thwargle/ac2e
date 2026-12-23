#pragma once
#include "AC2Font.h"

// A single draw list drives both the artwork and the laser hit regions.
class SAC2VRPanel : public SLeafWidget
{
public:
    SLATE_BEGIN_ARGS(SAC2VRPanel) {}
        SLATE_ARGUMENT(TWeakPtr<class FAC2VR>, Owner)
        SLATE_ARGUMENT(FString, Directory)
    SLATE_END_ARGS()
    void Construct(const FArguments& Args);
    void Refresh();
    bool Click(FVector2D Point);
    bool Covers(FVector2D Point) const;
    FVector2D ComputeDesiredSize(float) const override;
    int32 OnPaint(const FPaintArgs&,const FGeometry&,const FSlateRect&,FSlateWindowElementList&,
                  int32,const FWidgetStyle&,bool) const override;
private:
    struct FTile
    {
        FSlateRect Bounds;
        FString Text;
        FName Command;
        bool Enabled, Accent;
    };
    TArray<FTile> Tiles;
    TWeakPtr<class FAC2VR> Owner;
    FAC2Fonts Fonts;
    TSharedPtr<FAC2Font> Title, Label, Small;
    FString Heading, Hint;
    double WristUntil=0;
    FVector2D WristPoint=FVector2D::ZeroVector;
    FSlateRect Frame;
    const FTile* At(FVector2D P) const;
};
