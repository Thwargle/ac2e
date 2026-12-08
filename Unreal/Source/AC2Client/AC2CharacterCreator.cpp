#include "AC2CharacterUI.h"
#include "AC2GameMode.h"
#include "AC2GameUI.h"
#include "AC2Portrait.h"
#include "Components/SceneCaptureComponent2D.h"
#include "Engine/TextureRenderTarget2D.h"
#include "Engine/World.h"
#include "Engine/Texture2D.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Framework/Application/SlateApplication.h"
#include "Rendering/DrawElements.h"
#include "Styling/CoreStyle.h"
#include "Widgets/Images/SImage.h"
#include "Widgets/Input/SButton.h"
#include "Widgets/Input/SSlider.h"
#include "Widgets/Layout/SBorder.h"
#include "Widgets/Layout/SBox.h"
#include "Widgets/Layout/SScaleBox.h"
#include "Widgets/SCanvas.h"
#include "Widgets/SOverlay.h"
#include "Widgets/SWindow.h"
#include "Widgets/Text/STextBlock.h"

namespace
{
struct FPhysControl
{
    uint32 Type;
    const TCHAR *Name;
    const TCHAR *Fallback;
    int32 Tab;
};
// gmAvatarModificationUI::InitUITables / MakeCurrentMask, Legions 7160.
const FPhysControl Controls[] = {{2, TEXT("Height"), TEXT("Height"), 1},
                                 {1, TEXT("Build"), TEXT("Build"), 1},
                                 {4, TEXT("SkinTone"), TEXT("Skin tone"), 1},
                                 {8, TEXT("SkinDetail"), TEXT("Skin detail"), 1},
                                 {128, TEXT("Special"), TEXT("Special"), 1},
                                 {16, TEXT("HeadDetail"), TEXT("Head shape"), 0},
                                 {32, TEXT("HeadFrill"), TEXT("Hair style"), 0},
                                 {64, TEXT("FrillColor"), TEXT("Hair color"), 0},
                                 {2048, TEXT("FaceDetail"), TEXT("Face"), 0},
                                 {4096, TEXT("EyeColor"), TEXT("Eye color"), 0},
                                 {256, TEXT("ShirtClothingColor"), TEXT("Shirt color"), 2},
                                 {512, TEXT("PantsClothingColor"), TEXT("Pants color"), 2},
                                 {1024, TEXT("BootsClothingColor"), TEXT("Boots color"), 2}};
} // namespace

void SAC2CharacterUI::SetCreatorStep(int32 Step)
{
    PendingAvatar=INDEX_NONE;
    CreationStep = FMath::Clamp(Step, 0, 2);
    if (CreationStep == 0 && Lineup.IsValid())
    {
        // Rebuild from the retained drafts after customization.
        Lineup->Destroy();
        Lineup.Reset();
        LineupBrush.SetResourceObject(nullptr);
    }
    Message.Empty();
    if (Portrait.IsValid())
        Portrait->SetCamera(CreationStep == 1 && HeadZoom, Rotation);
    if (Lineup.IsValid())
    {
        Lineup->SetActorTickEnabled(CreationStep == 0);
        Lineup->Capture->bCaptureEveryFrame = CreationStep == 0;
    }
    if (Portrait.IsValid())
    {
        Portrait->SetActorTickEnabled(CreationStep != 0);
        Portrait->Capture->bCaptureEveryFrame = CreationStep != 0;
    }
    Refresh();
    if (CreationStep == 2 && NameEntry)
        FSlateApplication::Get().SetKeyboardFocus(NameEntry);
}
void SAC2CharacterUI::SetChoice(uint32 Type, int32 Index)
{
    const auto *A = Mode->CharacterCatalog.Avatar(Race, Sex);
    if (!A)
        return;
    int32 Count = Type == 1 ? A->Builds.Num() : Type == 2 ? A->Heights.Num() : A->Choices.FindRef(Type).Num();
    if (!Count)
        return;
    int32 &Current = Type == 1 ? BuildIndex : Type == 2 ? HeightIndex : Appearance.FindOrAdd(Type);
    Index = FMath::Clamp(Index, 0, Count - 1);
    if (Current == Index)
        return;
    Current = Index;
    PreviewDraft();
}
void SAC2CharacterUI::Randomize(bool All)
{
    const auto *A = Mode->CharacterCatalog.Avatar(Race, Sex);
    if (!A)
        return;
    uint32 Mask = 0;
    for (const auto& C : Controls) if (All || C.Tab == AppearanceTab) Mask |= C.Type;
    FAC2CharacterDraft Draft{Appearance, HeightIndex, BuildIndex};
    Draft.Randomize(*A, Mask, CreatorRandom);
    Appearance = MoveTemp(Draft.Appearance);
    HeightIndex = Draft.Height;
    BuildIndex = Draft.Build;
    PreviewDraft();
    Refresh();
}
namespace
{
// Native tree owns artwork, text, hit boxes and scrollbar thumbs. The controller supplies actions.
class SAC2CreatorLayout : public SLeafWidget
{
  public:
    SLATE_BEGIN_ARGS(SAC2CreatorLayout)
    {
    }
    SLATE_ARGUMENT(FAC2NativeUI *, UI)
    SLATE_ARGUMENT(FAC2Fonts *, Fonts)
    SLATE_ARGUMENT(TFunction<void()>, Update)
    SLATE_ARGUMENT(TFunction<void(uint32)>, Click)
    SLATE_ARGUMENT(TFunction<void(uint32, float)>, Slide)
    SLATE_ARGUMENT(TFunction<void(FVector2D, bool)>, Avatar)
    SLATE_ARGUMENT(TFunction<void(FVector2D)>, Activate)
    SLATE_ARGUMENT(TFunction<void(float)>, Wheel)
    SLATE_ARGUMENT(TFunction<void(float)>, Rotate)
    SLATE_ARGUMENT(
        TFunction<int32(const FAC2NativeNode &, FSlateWindowElementList &, int32, const FGeometry &)>, Scene)
    SLATE_END_ARGS()
    void Construct(const FArguments &A)
    {
        UI = A._UI;
        Fonts = A._Fonts;
        Update = A._Update;
        Click = A._Click;
        Slide = A._Slide;
        Avatar = A._Avatar;
        Activate = A._Activate;
        Wheel = A._Wheel;
        Rotate = A._Rotate;
        Scene = A._Scene;
    }
    virtual FVector2D ComputeDesiredSize(float) const override
    {
        return FVector2D(1024, 768);
    }
    virtual void Tick(const FGeometry &G, double T, float D) override
    {
        SLeafWidget::Tick(G, T, D);
        Update();
    }
    virtual int32 OnPaint(const FPaintArgs &, const FGeometry &G, const FSlateRect &,
                          FSlateWindowElementList &Out, int32 L, const FWidgetStyle &, bool) const override
    {
        return UI->Paint(Out, L, G, *Fonts,
                         [&](const FAC2NativeNode &N, int32 Layer) { return Scene(N, Out, Layer, G); });
    }
    virtual FReply OnMouseMove(const FGeometry &G, const FPointerEvent &E) override
    {
        FVector2D P = G.AbsoluteToLocal(E.GetScreenSpacePosition());
        if(Rotating)
        {Rotate((P.X-RotationPoint.X)*.6f);RotationPoint=P;return FReply::Handled();}
        UI->Hovered = 0;
        auto Order = UI->PaintOrder();
        for (int32 I = Order.Num() - 1; I >= 0; --I)
        {
            const auto &N = UI->Nodes[Order[I]];
            if (N.Kind == FAC2UILayout::Token(TEXT("button")) &&
                N.State != FAC2UILayout::Token(TEXT("ghosted")) && N.Clip.Contains(FIntPoint(P.X, P.Y)))
            {
                UI->Hovered = N.Id;
                break;
            }
        }
        if (Dragging)
        {
            MoveSlider(P);
            return FReply::Handled();
        }
        Avatar(P, false);
        return FReply::Handled();
    }
    virtual FReply OnMouseButtonDown(const FGeometry &G, const FPointerEvent &E) override
    {
        if (E.GetEffectingButton() != EKeys::LeftMouseButton)
            return FReply::Unhandled();
        OnMouseMove(G, E);
        FVector2D P = G.AbsoluteToLocal(E.GetScreenSpacePosition());
        UI->Pressed = UI->Hovered;
        if (UI->Pressed)
            return FReply::Handled().CaptureMouse(SharedThis(this));
        for (const auto &N : UI->Nodes)
            if (N.Kind == FAC2UILayout::Token(TEXT("scrollbar")) && N.Clip.Contains(FIntPoint(P.X, P.Y)))
            {
                Dragging = N.Id;
                MoveSlider(P);
                return FReply::Handled().CaptureMouse(SharedThis(this));
            }
        if(UI->Bounds(TEXT("MouseRotationOverField")).Contains(FIntPoint(P.X,P.Y)))
        {Rotating=true;RotationPoint=P;return FReply::Handled().CaptureMouse(SharedThis(this));}
        Avatar(P, true);
        return FReply::Handled();
    }
    virtual FReply OnMouseButtonUp(const FGeometry &G, const FPointerEvent &E) override
    {
        if (E.GetEffectingButton() != EKeys::LeftMouseButton)
            return FReply::Unhandled();
        OnMouseMove(G, E);
        uint32 Id = UI->Pressed;
        UI->Pressed = 0;
        Dragging = 0;
        Rotating = false;
        if (Id && Id == UI->Hovered)
            Click(Id);
        return FReply::Handled().ReleaseMouseCapture();
    }
    virtual void OnMouseLeave(const FPointerEvent &E) override
    { SLeafWidget::OnMouseLeave(E); UI->Hovered=0; Avatar(FVector2D(-1,-1),false); }
    virtual void OnMouseCaptureLost(const FCaptureLostEvent &) override
    { UI->Pressed=0; Dragging=0; Rotating=false; }
    virtual FReply OnMouseButtonDoubleClick(const FGeometry &G,const FPointerEvent &E) override
    {
        if(E.GetEffectingButton()!=EKeys::LeftMouseButton)return FReply::Unhandled();
        Activate(G.AbsoluteToLocal(E.GetScreenSpacePosition()));return FReply::Handled();
    }

  private:
    FAC2NativeUI *UI = nullptr;
    FAC2Fonts *Fonts = nullptr;
    uint32 Dragging = 0;
    bool Rotating=false;
    FVector2D RotationPoint;
    TFunction<void(float)> Rotate;
    TFunction<void()> Update;
    TFunction<void(uint32)> Click;
    TFunction<void(uint32, float)> Slide;
    TFunction<void(FVector2D, bool)> Avatar;
    TFunction<void(FVector2D)> Activate;
    TFunction<void(float)> Wheel;
    virtual FReply OnMouseWheel(const FGeometry &, const FPointerEvent &E) override
    {
        Wheel(E.GetWheelDelta());
        return FReply::Handled();
    }
    TFunction<int32(const FAC2NativeNode &, FSlateWindowElementList &, int32, const FGeometry &)> Scene;
    void MoveSlider(FVector2D P)
    {
        if (const auto *N = UI->Find(Dragging))
        {
            const auto *W = UI->Descendant(*N, TEXT("widget"));
            const int32 Axis=N->Attr(TEXT("horizontal"))?0:1;
            const float Thumb = W ? W->Rect.Size()[Axis] : 0;
            Slide(Dragging, FMath::Clamp(float(P[Axis] - N->Rect.Min[Axis] - Thumb / 2) /
                                             FMath::Max(1.f, N->Rect.Size()[Axis] - Thumb),
                                         0.f, 1.f));
        }
    }
};
} // namespace
void SAC2CharacterUI::BuildCredits()
{
    auto T=[](const TCHAR* Name){return FAC2UILayout::Token(Name);};
    const auto &Layout=CreatorLayout.Layouts[0x22000022];
    const auto *Field=Layout.Find(TEXT("TextField"));
    if (!Field) return;
    TMap<uint32,uint32> Attrs;
    for (const auto &S:Field->States) for (const auto &A:S.Attributes) Attrs.Add(A.Key,A.Value);
    if (CreditsText.IsEmpty())
    {
        FAC2DatArchive Local;FString Error;
        if (Local.Open(Mode->DatDirectory/TEXT("local_English.dat"),3,Error))
            for (int32 I=1;I<=1024;++I)
            {
                FString S=AC2ReadUIString(Local,Attrs.FindRef(T(TEXT("stringtable"))),T(*FString::Printf(TEXT("ID_Credits%d"),I)));
                if (S.IsEmpty()) break;
                CreditsText+=S+TEXT("\n");
            }
    }
    const float Elapsed=FPlatformTime::Seconds()-CreditsStart;
    const auto *Picture=Layout.Find(TEXT("PictureField"));
    TMap<uint32,uint32> Pictures;
    if (Picture) for (const auto &S:Picture->States) for (const auto &A:S.Attributes) Pictures.Add(A.Key,A.Value);
    TArray<uint32> Images;
    for (int32 I=0;I<128;++I)
    {
        uint32 Id=Pictures.FindRef(T(*FString::Printf(TEXT("ID_Picture%d"),I)));
        if(!Id)break;Images.Add(Id);
    }
    if (!Images.IsEmpty())
    {
        const int32 Index=int32(Elapsed/6)%Images.Num();
        if(auto *Texture=Assets->Texture(Images[Index],true))
        {
            FAC2NativeNode N;N.Id=T(TEXT("PictureField"));N.Z=300;
            FIntPoint Origin(Pictures.FindRef(T(*FString::Printf(TEXT("x_%d"),Index%4))),Pictures.FindRef(T(*FString::Printf(TEXT("y_%d"),Index%4))));
            N.Rect=FIntRect(Origin,Origin+FIntPoint(Texture->GetSizeX(),Texture->GetSizeY()));N.Clip=FIntRect(0,0,1024,768);
            FAC2UIArt Art;Art.Image=Images[Index];N.Media.Add(Art);CreatorLayout.Nodes.Add(MoveTemp(N));
        }
    }
    const int32 Left=Attrs.FindRef(T(TEXT("left_margin"))),Right=Attrs.FindRef(T(TEXT("right_margin")));
    // Resolve the DAT text template first so wrapping and scrolling use its font and margins.
    CreatorLayout.Text.Add(0xeaca811a,CreditsText);
    CreatorLayout.Template(0x22000022,0xeaca811au,FIntRect(Left,0,1024-Right,768),FIntRect(0,0,1024,768));
    if (CreatorLayout.Nodes.IsEmpty())return;
    auto &Text=CreatorLayout.Nodes.Last();
    auto Font=Fonts.Get(Text.Attr(TEXT("font"),0x42000024));
    if(!Font)return;
    const int32 Height=Font->Lines(CreditsText,Text.Rect.Width()).Num()*Font->Height;
    const int32 Y=768-FMath::RoundToInt(Elapsed*40);
    Text.Rect=FIntRect(Left,Y,1024-Right,Y+Height);Text.Clip=FIntRect(Left,0,1024-Right,768);
    Text.Attributes.Add(T(TEXT("center")),1);
    if(Y+Height<0){Screen=EScreen::Select;Refresh();}
}
void SAC2CharacterUI::BuildCreatorLayout()
{
    const auto *A = Mode->CharacterCatalog.Avatar(Race, Sex);
    if (!A)
        return;
    auto T = [](const TCHAR *Name) { return FAC2UILayout::Token(Name); };
    CreatorLayout.Begin(FIntPoint(1024, 768));
    CreatorLayout.Text.Reset();
    CreatorLayout.Visibility.Reset();
    CreatorLayout.States.Reset();
    SelectionRows.Reset();
    if (Screen==EScreen::Credits) {BuildCredits();CreatorLayout.Prepare(*Assets,Fonts);return;}
    if (Screen == EScreen::Select)
    {
        CreatorLayout.Root(0x22000002, TEXT("Viewport"));
        CreatorLayout.Root(0x22000002, TEXT("PortalViewport"));
        CreatorLayout.Visibility.Add(T(TEXT("RestoreButton")),false);
        const bool Connected = Mode->Network && Mode->Network->IsSelection();
        CreatorLayout.States.Add(T(TEXT("DeleteButton")),T(Connected && Mode->Characters.Active()?TEXT("normal"):TEXT("ghosted")));
        CreatorLayout.States.Add(T(TEXT("CreateButton")),
                                 T(Connected && Mode->Characters.Characters.Num() < Mode->Network->AllowedCharacters ? TEXT("normal") : TEXT("ghosted")));
        CreatorLayout.States.Add(T(TEXT("EnterButton")),
                                 T(Connected && Mode->Characters.Active() ? TEXT("normal") : TEXT("ghosted")));
        CreatorLayout.Positions.Add(0xb9d70117, float(Page)/FMath::Max(1,Mode->Characters.Characters.Num()-5));
        CreatorLayout.Text.Add(T(TEXT("ErrorMsg")), Message);
        CreatorLayout.Root(0x22000002, TEXT("BackgroundField"));
        CreatorLayout.Root(0x22000002, TEXT("EnterButtonField"));
        FIntRect List = CreatorLayout.Bounds(TEXT("CharacterListBox"));
        for (int32 I = Page; I < FMath::Min(Page + 5, Mode->Characters.Characters.Num()); ++I)
        {
            const auto &P = Mode->Characters.Characters[I];
            CreatorLayout.Text.Add(T(TEXT("list_box_item")), P.Name);
            CreatorLayout.States.Add(
                T(TEXT("list_box_item")),
                T(P.Id == Mode->Characters.ActiveId ? TEXT("highlight") : TEXT("normal")));
            FIntPoint Origin = List.Min + FIntPoint(0, (I - Page) * 20);
            CreatorLayout.Template(0x22000002, TEXT("list_box_item"),
                                   FIntRect(Origin, Origin + FIntPoint(List.Width(), 20)), List, T(TEXT("CharacterListBox")));
            // Keep the complete DAT highlight (blue text on its gray strip), not
            // an almost-identical gold/white label. The whole painted row is a hit.
            auto& Row = CreatorLayout.Nodes.Last();
            SelectionRows.Add(Row.Clip);
            // gmCharacterSelectionUI::ListenToMessage truncates names before
            // painting. Do not center a long name beyond both edges of its row.
            if (const auto Font = Fonts.Get(Row.Attr(TEXT("font"))))
            {
                const int32 Width = Row.Rect.Width()-Row.Attr(TEXT("left_margin"))-Row.Attr(TEXT("right_margin"));
                if (Font->Width(Row.Text) > Width)
                {
                    while (!Row.Text.IsEmpty() && Font->Width(Row.Text + TEXT("...")) > Width) Row.Text.LeftChopInline(1);
                    Row.Text += TEXT("...");
                }
            }
        }
        BuildSelectionHint();
        if (!DeletePending.IsEmpty())
        {
            // A modal native confirmation tree owns all pointer hits while it is open.
            for (auto &N:CreatorLayout.Nodes)
                if (N.Kind==T(TEXT("button"))) N.State=T(TEXT("ghosted"));
            const auto *Character=Mode->Characters.Active();
            CreatorLayout.Text.Add(T(TEXT("QuestionText")),FString::Printf(TEXT("Delete %s? This permanently removes this character."),Character?*Character->Name:TEXT("this character")));
            CreatorLayout.Root(0x22000005,TEXT("ConfirmationField"));
            for (auto &N:CreatorLayout.Nodes) if (N.Id==T(TEXT("ConfirmationField"))) N.Z=-1;
        }
    }
    else if (CreationStep == 0)
    {
        uint32 State = T(TEXT("stateless"));
        if (Mode->CharacterCatalog.Avatars.IsValidIndex(HoveredAvatar))
        {
            const auto &Choice = Mode->CharacterCatalog.Avatars[HoveredAvatar];
            State = FAC2UILayout::Token(FAC2CharacterCatalog::RaceName(Choice.Race).ToLower() +
                                        (Choice.Sex == 4096 ? TEXT("male") : TEXT("female")));
        }
        CreatorLayout.States.Add(T(TEXT("RaceDescField")), State);
        CreatorLayout.Root(0x22000006, TEXT("AvatarSelectionViewport"));
        CreatorLayout.Root(0x22000006, TEXT("AvatarSelectionFieldBottom"));
        CreatorLayout.Root(0x22000006, TEXT("AvatarSelectionFieldTop"));
    }
    else
    {
        const TCHAR *Parts[] = {TEXT("Head"), TEXT("Body"), TEXT("Clothing")};
        for (int32 I = 0; I < 3; ++I)
        {
            CreatorLayout.Visibility.Add(T(*(FString(Parts[I]) + TEXT("Field"))), I == AppearanceTab);
            CreatorLayout.States.Add(
                T(*(FString(Parts[I]) + TEXT("Button"))),
                T(I == AppearanceTab || CreationStep == 2 ? TEXT("ghosted") : TEXT("normal")));
        }
        for (const auto &C : Controls)
        {
            const int32 Count = C.Type == 1   ? A->Builds.Num()
                                : C.Type == 2 ? A->Heights.Num()
                                              : A->Choices.FindRef(C.Type).Num();
            FString Name = C.Name;
            CreatorLayout.Visibility.Add(T(*(Name + TEXT("Field"))), Count > 0 && C.Tab == AppearanceTab);
            CreatorLayout.Text.Add(T(*(Name + TEXT("Label"))),
                                   A->Labels.Contains(C.Type) ? A->Labels[C.Type] : C.Fallback);
            const int32 Value = C.Type == 1   ? BuildIndex
                                : C.Type == 2 ? HeightIndex
                                              : Appearance.FindRef(C.Type);
            CreatorLayout.Positions.Add(T(*(Name + TEXT("Slider"))),
                                        Count > 1 ? float(Value) / (Count - 1) : 0);
            if (CreationStep == 2 || Count <= 1)
            {
                CreatorLayout.States.Add(T(*(Name + TEXT("LeftButton"))), T(TEXT("ghosted")));
                CreatorLayout.States.Add(T(*(Name + TEXT("RightButton"))), T(TEXT("ghosted")));
            }
        }
        CreatorLayout.Positions.Add(T(TEXT("RotationSlider")), (Rotation + 180) / 360);
        CreatorLayout.Root(0x22000007, *(FAC2CharacterCatalog::RaceName(Race).ToLower() + TEXT("Viewport")));
        CreatorLayout.Root(0x22000007, TEXT("AvatarModificationField"));
        CreatorLayout.Root(0x22000007, TEXT("TorchViewport"));
        if (CreationStep == 2)
        {
            CreatorLayout.States.Add(T(TEXT("ButtonField")), T(TEXT("nonadminclient")));
            CreatorLayout.Text.Add(T(TEXT("NameEntry")), TEXT(""));
            CreatorLayout.Text.Add(T(TEXT("GenerationConfirmationErrorMsg")), Message);
            CreatorLayout.Root(0x22000008, TEXT("GenerationConfirmationField"));
        }
    }
    CreatorLayout.Prepare(*Assets, Fonts);
    UpdateSceneOverlays();
}
int32 SAC2CharacterUI::CharacterAt(FVector2D Point) const
{
    if (Screen != EScreen::Select || ShowSelectionOptions || !DeletePending.IsEmpty() ||
        (!Mode->Network || !Mode->Network->IsSelection())) return INDEX_NONE;
    for (int32 I = 0; I < SelectionRows.Num(); ++I)
    {
        const auto& R = SelectionRows[I];
        if (Point.X >= R.Min.X && Point.X < R.Max.X && Point.Y >= R.Min.Y && Point.Y < R.Max.Y)
            return Page + I;
    }
    const FIntRect View = CreatorLayout.Bounds(TEXT("Viewport"));
    if (Selection.IsValid() && Point.X >= View.Min.X && Point.X < View.Max.X &&
        Point.Y >= View.Min.Y && Point.Y < View.Max.Y)
        return Selection->PickAvatar((Point-FVector2D(View.Min))/FVector2D(View.Size()));
    return INDEX_NONE;
}
void SAC2CharacterUI::BuildSelectionHint()
{
    const int32 Index = CharacterAt(SelectionPointer);
    if (!Mode->Characters.Characters.IsValidIndex(Index)) return;
    const auto& Character = Mode->Characters.Characters[Index];
    const FString Hint = Character.Name + (Character.Id == Mode->Characters.ActiveId ? TEXT(" (selected)") : TEXT("")) +
        TEXT("\nClick to select. Double-click to enter world.");
    // The DAT tooltip's frame and font make list and model hits discoverable;
    // keep the selected row unchanged while hovering another character.
    constexpr uint32 Tooltip = 0xf7c721aa, TooltipText = 0xd5a32d4d;
    const FIntRect View(0,0,1024,768);
    const int32 Start = CreatorLayout.Nodes.Num();
    if (!CreatorLayout.Template(0x22000005,Tooltip,FIntRect(0,0,360,100),View)) return;
    const auto* Text = CreatorLayout.Find(TooltipText);
    const auto Font = Text ? Fonts.Get(Text->Attr(TEXT("font"),0x4200000c)) : nullptr;
    const int32 Left = Text ? Text->Attr(TEXT("left_margin")) : 2;
    const int32 Right = Text ? Text->Attr(TEXT("right_margin")) : 2;
    const int32 Top = Text ? Text->Attr(TEXT("top_margin")) : 0;
    const int32 Bottom = Text ? Text->Attr(TEXT("bottom_margin")) : 0;
    CreatorLayout.Nodes.SetNum(Start);
    if (!Font) return;
    int32 TextWidth = 0;
    for (const auto& Line : Font->Lines(Hint)) TextWidth = FMath::Max(TextWidth,FMath::CeilToInt(Font->Width(Line)));
    const int32 Width = FMath::Clamp(TextWidth+Left+Right+8,16,360);
    const int32 Height = Font->Lines(Hint,Width-Left-Right-8).Num()*int32(Font->Height)+Top+Bottom+8;
    FVector2D At = SelectionPointer+FVector2D(16,20);
    if (At.X+Width > View.Max.X) At.X = SelectionPointer.X-Width-12;
    if (At.Y+Height > View.Max.Y) At.Y = SelectionPointer.Y-Height-12;
    const FIntPoint Origin(FMath::Clamp(int32(At.X),0,1024-Width),FMath::Clamp(int32(At.Y),0,768-Height));
    CreatorLayout.Template(0x22000005,Tooltip,FIntRect(Origin,Origin+FIntPoint(Width,Height)),View);
    for (int32 I=Start;I<CreatorLayout.Nodes.Num();++I)
    {
        auto& N = CreatorLayout.Nodes[I];
        if (N.Parent==INDEX_NONE) N.Z=-100; // Above the selection scene and controls, never a hit target.
        if (N.Id==TooltipText) { N.Text=Hint; N.Rect.Min+=FIntPoint(4,4); N.Rect.Max-=FIntPoint(4,4); N.Clip=N.Rect; }
    }
}

void SAC2CharacterUI::UpdateSceneOverlays()
{
    TSet<uint32> Active;
    for(const TCHAR* Name:{TEXT("PortalViewport"),TEXT("TorchViewport")})
        if(const auto* N=CreatorLayout.Find(Name);N && N->Attr(TEXT("uiscene")))
        {
            Active.Add(N->Id);
            if(SceneOverlays.Contains(N->Id))continue;
            auto* P=Mode->GetWorld()->SpawnActor<AAC2Portrait>(FVector(0,0,-800000-SceneOverlays.Num()*100000),FRotator::ZeroRotator);
            SceneOverlays.Add(N->Id,P);
            if(P && P->ShowScene(Mode->DatDirectory,N->Attr(TEXT("uiscene")),N->Rect.Size()))
            {
                FSlateBrush B;B.SetResourceObject(P->Composite);B.ImageSize=FVector2D(N->Rect.Size());B.DrawAs=ESlateBrushDrawType::Image;
                // AAC2Portrait's compositor handles SceneTool's screen-right axis.
                SceneOverlayBrushes.Add(N->Id,B);
            }
        }
    for(auto It=SceneOverlays.CreateIterator();It;++It)
        if(!Active.Contains(It.Key()))
        {if(It.Value().IsValid())It.Value()->Destroy();SceneOverlayBrushes.Remove(It.Key());It.RemoveCurrent();}

}
void SAC2CharacterUI::CreatorSlider(uint32 Id, float Value)
{
    if (Screen==EScreen::Select && DeletePending.IsEmpty() && !ShowSelectionOptions && Id==0xb9d70117)
    {Page=FMath::RoundToInt(Value*FMath::Max(0,Mode->Characters.Characters.Num()-5));return;}
    if (Screen != EScreen::Create || CreationStep != 1)
        return;
    if (Id == FAC2UILayout::Token(TEXT("RotationSlider")))
    {
        Rotation = Value * 360 - 180;
        if (Portrait.IsValid())
            Portrait->SetCamera(HeadZoom, Rotation);
        return;
    }
    const auto *A = Mode->CharacterCatalog.Avatar(Race, Sex);
    if (!A)
        return;
    for (const auto &C : Controls)
        if (Id == FAC2UILayout::Token(FString(C.Name) + TEXT("Slider")))
        {
            int32 Count = C.Type == 1   ? A->Builds.Num()
                          : C.Type == 2 ? A->Heights.Num()
                                        : A->Choices.FindRef(C.Type).Num();
            SetChoice(C.Type, FMath::RoundToInt(Value * FMath::Max(0, Count - 1)));
            return;
        }
}
void SAC2CharacterUI::CreatorAction(uint32 Id)
{
    auto Is = [Id](const TCHAR *Name) { return Id == FAC2UILayout::Token(Name); };
    if (Screen == EScreen::Select)
    {
        if (!DeletePending.IsEmpty())
        {
            if (Is(TEXT("NoButton"))) {DeletePending.Empty();Message.Empty();return;}
            if (Is(TEXT("YesButton")))
            {
                FString CharacterId=MoveTemp(DeletePending);DeletePending.Empty();
                if (Mode->Network) {Mode->Network->DeleteCharacter(CharacterId);Message=TEXT("Deleting character...");}
            }
            return;
        }
        if (Is(TEXT("DeleteButton")) && Mode->Network && Mode->Network->IsSelection() && Mode->Characters.Active())
        {DeletePending=Mode->Characters.ActiveId;return;}
        if (Is(TEXT("CreditsButton")))
        {Screen=EScreen::Credits;CreditsStart=FPlatformTime::Seconds();Refresh();return;}
        if (Is(TEXT("OptionsButton")))
        {ShowSelectionOptions=true; Refresh(); return;}
        if (Is(TEXT("CreateButton")) && Mode->Network && Mode->Network->IsSelection() && Mode->Characters.Characters.Num() < Mode->Network->AllowedCharacters)
        {
            Open(EScreen::Create);
            return;
        }
        if (Is(TEXT("EnterButton")))
        {
            Enter();
            return;
        }
        if (Id == 0x69fd2076)
        {
            Page = FMath::Max(0, Page - 1);
            return;
        }
        if (Id == 0x260afc72)
        {
            Page = FMath::Min(FMath::Max(0, Mode->Characters.Characters.Num() - 5), Page + 1);
            return;
        }
        if (Is(TEXT("QuitButton")))
        {
            Mode->GetWorld()->GetFirstPlayerController()->ConsoleCommand(TEXT("quit"));
            return;
        }
        return;
    }
    if (CreationStep == 2)
    {
        if (Is(TEXT("CancelButton")))
            SetCreatorStep(1);
        if (Is(TEXT("EnterButton")))
            Create();
        return;
    }
    if (Is(TEXT("CancelButton")))
    {
        Open(EScreen::Select);
        return;
    }
    if (Is(TEXT("BackButton")))
    {
        SetCreatorStep(0);
        return;
    }
    if (Is(TEXT("NextButton")))
    {
        if (PreviewReady())
            SetCreatorStep(2);
        return;
    }
    if (Is(TEXT("RandomizeCurrentButton")))
    {
        Randomize(false);
        return;
    }
    if (Is(TEXT("RandomizeAllButton")))
    {
        Randomize(true);
        return;
    }
    if (Is(TEXT("ZoomButton")))
    {
        HeadZoom = !HeadZoom;
        if (Portrait.IsValid())
            Portrait->SetCamera(HeadZoom, Rotation);
        return;
    }
    const TCHAR *Parts[] = {TEXT("HeadButton"), TEXT("BodyButton"), TEXT("ClothingButton")};
    for (int32 I = 0; I < 3; ++I)
        if (Is(Parts[I]))
        {
            AppearanceTab = I;
            HeadZoom = I == 0;
            if (Portrait.IsValid())
                Portrait->SetCamera(HeadZoom, Rotation);
            return;
        }
    for (const auto &C : Controls)
    {
        FString Name = C.Name;
        const int32 Value = C.Type == 1 ? BuildIndex : C.Type == 2 ? HeightIndex : Appearance.FindRef(C.Type);
        if (Is(*(Name + TEXT("LeftButton"))))
        {
            SetChoice(C.Type, Value - 1);
            return;
        }
        if (Is(*(Name + TEXT("RightButton"))))
        {
            SetChoice(C.Type, Value + 1);
            return;
        }
    }
}
TSharedRef<SWidget> SAC2CharacterUI::Creation()
{
    if (Screen == EScreen::Create && CreationStep == 0 && !Lineup.IsValid())
    {
        Lineup = Mode->GetWorld()->SpawnActor<AAC2Portrait>(FVector(0, 0, -600000), FRotator::ZeroRotator);
        if (Lineup.IsValid() && Lineup->ShowLineup(Mode->DatDirectory, Mode->CharacterCatalog, CreatorDrafts))
        {
            LineupBrush.SetResourceObject(Lineup->Composite);
            LineupBrush.ImageSize = FVector2D(1024, 619);
            LineupBrush.DrawAs = ESlateBrushDrawType::Image;
        }
        else
        {
            UE_LOG(LogTemp, Warning, TEXT("Avatar preview failed: %s"),
                Lineup.IsValid() ? *Lineup->LineupError : TEXT("Could not create preview actor"));
        }
    }
    BuildCreatorLayout();
    auto View =
        SAssignNew(CreatorView,SAC2CreatorLayout)
            .UI(&CreatorLayout)
            .Fonts(&Fonts)
            .Update([this]() { BuildCreatorLayout(); })
            .Click([this](uint32 Id) { CreatorAction(Id); })
            .Slide([this](uint32 Id, float V) { CreatorSlider(Id, V); })
            .Rotate([this](float Degrees) {
                if(Screen!=EScreen::Create || CreationStep!=1 || !Portrait.IsValid())return;
                Rotation=FRotator::NormalizeAxis(Rotation+Degrees);
                Portrait->SetCamera(HeadZoom,Rotation);
            })
            .Wheel([this](float V) {
                if (Screen == EScreen::Select && DeletePending.IsEmpty() && !ShowSelectionOptions)
                    Page = FMath::Clamp(Page - FMath::RoundToInt(V), 0,
                                        FMath::Max(0, Mode->Characters.Characters.Num() - 5));
            })
            .Activate([this](FVector2D P){
                const int32 Index=CharacterAt(P);
                // Retail selects the double-clicked row/object before EnterWorld.
                if(Mode->Characters.Characters.IsValidIndex(Index)){SelectCharacter(Index);Enter();}
            })
            .Avatar([this](FVector2D P, bool Click) {
                if (Screen==EScreen::Credits)
                {if(Click){Screen=EScreen::Select;Refresh();}return;}
                if (!DeletePending.IsEmpty()) return;
                if (Screen == EScreen::Select)
                {
                    SelectionPointer=P;
                    if (Click) SelectCharacter(CharacterAt(P));
                    return;
                }
                if (CreationStep != 0 || !Lineup.IsValid() || PendingAvatar!=INDEX_NONE)
                    return;
                FIntRect R = CreatorLayout.Bounds(TEXT("AvatarSelectionViewport"));
                HoveredAvatar = R.Contains(FIntPoint(P.X, P.Y))
                                    ? Lineup->PickAvatar((P - FVector2D(R.Min)) / FVector2D(R.Size()))
                                    : INDEX_NONE;
                Lineup->HoverAvatar(HoveredAvatar);
                if (Click && Mode->CharacterCatalog.Avatars.IsValidIndex(HoveredAvatar))
                {
                    if(!Lineup->BeginAvatarSelection(HoveredAvatar))return;
                    PendingAvatar=HoveredAvatar;
                    const auto &A = Mode->CharacterCatalog.Avatars[HoveredAvatar];
                    Race = A.Race;
                    Sex = A.Sex;
                    ResetAppearance();
                }
            })
            .Scene([this](const FAC2NativeNode &N, FSlateWindowElementList &Out, int32 Layer,
                          const FGeometry &G) {
                const FString ViewportName =
                    Screen == EScreen::Select ? TEXT("Viewport")
                    : CreationStep == 0 ? TEXT("AvatarSelectionViewport")
                                        : FAC2CharacterCatalog::RaceName(Race).ToLower() + TEXT("Viewport");
                if (const auto* Overlay=SceneOverlayBrushes.Find(N.Id))
                {
                    if(Overlay->GetResourceObject())FSlateDrawElement::MakeBox(Out,++Layer,
                        G.ToPaintGeometry(FVector2D(N.Rect.Size()),FSlateLayoutTransform(FVector2D(N.Rect.Min))),Overlay);
                    return Layer;
                }
                if (N.Id != FAC2UILayout::Token(ViewportName))
                    return Layer;
                FIntRect R = N.Rect;
                const FSlateBrush *B =
                    Screen == EScreen::Select ? &SelectionBrush : Screen == EScreen::Create && CreationStep == 0 ? &LineupBrush : &PortraitBrush;
                if (R.Width() > 0 && B->GetResourceObject())
                    FSlateDrawElement::MakeBox(
                        Out, ++Layer,
                        G.ToPaintGeometry(FVector2D(R.Size()), FSlateLayoutTransform(FVector2D(R.Min))), B);
                return Layer;
            });
    auto Overlay = SNew(SOverlay);
    Overlay->AddSlot()[View];
    if (Screen == EScreen::Create && CreationStep == 0 && !LineupBrush.GetResourceObject())
    {
        FString Detail = TEXT("The avatar preview could not be loaded.");
        if (Lineup.IsValid() && !Lineup->LineupError.IsEmpty()) Detail += TEXT("\n") + Lineup->LineupError;
        Overlay->AddSlot().HAlign(HAlign_Center).VAlign(VAlign_Center)
            [SNew(STextBlock).WrapTextAt(640).Justification(ETextJustify::Center).Text(FText::FromString(Detail))];
    }
    if (ShowSelectionOptions)
        Overlay->AddSlot()[SAssignNew(SelectionOptions,SAC2GameUI).Mode(Mode.Get()).Frontend(true)
            .OnClose_Lambda([this]{ShowSelectionOptions=false; Refresh();FSlateApplication::Get().SetKeyboardFocus(AsShared());})];
    if (Screen == EScreen::Create && CreationStep == 2)
    {
        auto EntryCanvas = SNew(SCanvas).Visibility(EVisibility::SelfHitTestInvisible);
        FIntRect R = CreatorLayout.Bounds(TEXT("NameEntry"));
        const auto *N = CreatorLayout.Find(TEXT("NameEntry"));
        EntryCanvas->AddSlot()
            .Position(FVector2D(R.Min))
            .Size(FVector2D(
                R.Size()))[SAssignNew(NameEntry, SAC2TextEntry)
                               .Text(DraftName)
                               .Font(Fonts.Get(N ? N->Attr(TEXT("font"), 0x42000024) : 0x42000024))
                               .OnTextChanged_Lambda([this](const FText &V) { DraftName = V.ToString(); })
                               .OnEnter_Lambda([this]() { Create(); })
                               .OnEscape_Lambda([this]() { SetCreatorStep(1); })];
        Overlay->AddSlot()[EntryCanvas];
    }
    return Overlay;
}

bool SAC2CharacterUI::SmokeAppearance(FString &Error)
{
    Race = 1;
    Sex = 4096;
    ResetAppearance();
    PreviewDraft();
    const auto *A = Mode->CharacterCatalog.Avatar(Race, Sex);
    for (const auto &C : Controls)
    {
        if (C.Type <= 2)
            continue;
        const auto *Choices = A->Choices.Find(C.Type);
        if (!Choices || Choices->Num() < 2)
            continue;
        const uint32 Before = Portrait->Fingerprint();
        SetChoice(C.Type, Appearance.FindRef(C.Type) == Choices->Num() - 1 ? 0 : Choices->Num() - 1);
        if (!PreviewReady() || Before == Portrait->Fingerprint())
        {
            Error = FString::Printf(TEXT("Appearance did not change rendered assets: %s"), C.Name);
            return false;
        }
        UE_LOG(LogTemp, Display, TEXT("AC2 creator appearance verified: %s %08X -> %08X"), C.Name, Before,
               Portrait->Fingerprint());
    }
    return true;
}
void SAC2CharacterUI::SmokeCreatorPage(int32 Tab, bool Confirm)
{
    if (Tab < 0)
        HoveredAvatar = 0;
    if (Confirm)
        DraftName = TEXT("UI Adventurer");
    CreationStep = Tab < 0 ? 0 : Confirm ? 2 : 1;
    AppearanceTab = FMath::Max(0, Tab);
    HeadZoom = Tab == 0;
    if (Portrait.IsValid())
    {
        Portrait->SetCamera(!Confirm && HeadZoom, Rotation);
        Portrait->SetActorTickEnabled(CreationStep != 0);
        Portrait->Capture->bCaptureEveryFrame = CreationStep != 0;
    }
    if (Lineup.IsValid())
    {
        Lineup->SetActorTickEnabled(CreationStep == 0);
        Lineup->Capture->bCaptureEveryFrame = CreationStep == 0;
    }
    Refresh();
}

bool SAC2CharacterUI::SmokeEyes(bool Last)
{
    Race = 16;
    Sex = 4096;
    ResetAppearance();
    const auto *A = Mode->CharacterCatalog.Avatar(Race, Sex);
    Appearance[4096] = Last ? A->Choices[4096].Num() - 1 : 0;
    PreviewDraft();
    SmokeCreatorPage(0);
    return PreviewReady();
}
bool SAC2CharacterUI::SmokeCreatorDrafts(FString& Error)
{
    auto Fail = [&](const TCHAR* Why) { Error = Why; return false; };
    Race=1;Sex=4096;ResetAppearance();CreationStep=1;
    const auto* A=Mode->CharacterCatalog.Avatar(Race,Sex);
    if(!A) return Fail(TEXT("Missing Human draft"));
    Appearance[256]=(Appearance.FindRef(256)+1)%A->Choices[256].Num();
    HeightIndex=A->Heights.Num()-1;PreviewDraft();
    const auto Saved=Appearance;const int32 SavedHeight=HeightIndex;
    if(!Portrait.IsValid()) return Fail(TEXT("Missing draft preview"));
    const uint32 Visual=Portrait->Fingerprint();
    Race=16;Sex=8192;ResetAppearance();PreviewDraft();
    Race=1;Sex=4096;ResetAppearance();PreviewDraft();
    if(HeightIndex!=SavedHeight || !Saved.OrderIndependentCompareEqual(Appearance) || Portrait->Fingerprint()!=Visual)
        return Fail(TEXT("Switching avatars lost the customized draft"));
    SetCreatorStep(0);
    const int32 Index=Mode->CharacterCatalog.Avatars.IndexOfByPredicate([](const auto& V){return V.Race==1 && V.Sex==4096;});
    if(!Lineup.IsValid() || !Lineup->Ready || Lineup->LineupFingerprint(Index)!=Visual)
        return Fail(TEXT("Lineup does not show the retained creator appearance"));
    const FVector2D Point=Lineup->AvatarPoint(Index);
    if(Point.X<=.5 || Lineup->PickAvatar(Point)!=Index)
        return Fail(TEXT("Native screen-right Human avatar or mirrored picking is incorrect"));
    UE_LOG(LogTemp,Display,TEXT("AC2 creator drafts: appearance/body retained across avatars; native lineup and picking verified"));
    return true;
}
bool SAC2CharacterUI::SmokeAvatarPicking(int32 Step, FString& Error)
{
    auto Fail=[&](const FString& Why){Error=Why;return false;};
    if(!Mode.IsValid() || !CreatorView || !Lineup.IsValid() || !Lineup->Ready)
        return Fail(FString::Printf(TEXT("Creation lineup unavailable (mode=%d view=%d actor=%d): %s"),
            Mode.IsValid(), CreatorView.IsValid(), Lineup.IsValid(), Lineup.IsValid() ? *Lineup->LineupError : TEXT("missing preview actor")));
    // Fixed points on visible bodies in the native 1024x768 page, taken from
    // the rendered lineup, not generated by the picker or projected bounds.
    // The first reproduces the reported Empyrean/Tumerok rectangle overlap.
    struct FProbe { FVector2D Point; uint32 Race, Sex; };
    const FProbe Probes[] = {
        {{195,303},16,8192}, {{235,402},4,8192}, {{355,400},1,8192}, {{430,345},2,8192},
        {{449,465},8,8192}, {{541,327},16,4096}, {{585,548},8,4096}, {{614,380},4,4096},
        {{706,345},2,4096}, {{820,395},1,4096}
    };
    if(Step==11)
    {
        if(CreationStep!=1 || PendingAvatar!=INDEX_NONE || Race!=16 || Sex!=8192 || !PreviewReady())
            return Fail(TEXT("Empyrean click did not complete native animation into customization"));
        UE_LOG(LogTemp,Display,TEXT("AC2 creator picking: Empyrean click completed native selection animation"));
        return true;
    }
    if(CreationStep!=0)return Fail(TEXT("Hover unexpectedly left avatar selection"));
    const auto R=CreatorLayout.Bounds(TEXT("AvatarSelectionViewport"));
    const auto Pick=[&](FVector2D P){return Lineup->PickAvatar((P-FVector2D(R.Min))/FVector2D(R.Size()));};
    if (Step == 2)
    {
        // Picking alone also succeeds when a cooked material fails to composite the
        // scene. Sample the displayed widget at the same ten visible body locations.
        TArray<FColor> Pixels;
        FIntVector Size(0);
        if (!FSlateApplication::Get().TakeScreenshot(CreatorView.ToSharedRef(), Pixels, Size))
            return Fail(TEXT("Could not read the displayed avatar chooser"));
        TSet<uint32> Colors;
        for(const auto& Probe:Probes)
        {
            const int32 X = FMath::RoundToInt(Probe.Point.X * Size.X / 1024);
            const int32 Y = FMath::RoundToInt(Probe.Point.Y * Size.Y / 768);
            bool Visible = false;
            for (int32 Dy = -2; Dy <= 2; ++Dy)
                for (int32 Dx = -2; Dx <= 2; ++Dx)
                {
                    const FColor& Pixel = Pixels[FMath::Clamp(Y + Dy, 0, Size.Y - 1) * Size.X +
                                                 FMath::Clamp(X + Dx, 0, Size.X - 1)];
                    Colors.Add(Pixel.ToPackedARGB());
                    Visible |= FMath::Max3(Pixel.R, Pixel.G, Pixel.B) > 12;
                }
            if (!Visible) return Fail(FString::Printf(TEXT("Avatar %08x is black on screen"), Probe.Race | Probe.Sex));
        }
        if (Colors.Num() < 10) return Fail(TEXT("Avatar chooser has no visible scene detail"));
    }
    if(Step==0)
    {
        TSet<int32> Seen;
        for(const auto& Probe:Probes)
        {
            const int32 Index=Pick(Probe.Point);
            if(!Mode->CharacterCatalog.Avatars.IsValidIndex(Index) || Mode->CharacterCatalog.Avatars[Index].Race!=Probe.Race ||
               Mode->CharacterCatalog.Avatars[Index].Sex!=Probe.Sex)
                return Fail(FString::Printf(TEXT("Visible body at %.0f,%.0f: expected %u/%u, picked avatar %d"),Probe.Point.X,Probe.Point.Y,Probe.Race,Probe.Sex,Index));
            Seen.Add(Index);
        }
        if(Seen.Num()!=Mode->CharacterCatalog.Avatars.Num())return Fail(TEXT("Visible probes did not cover all ten race/sex choices"));
        if(Pick(FVector2D(510,200))!=INDEX_NONE || Lineup->PickAvatar(FVector2D(-.01,.5))!=INDEX_NONE ||
           Lineup->PickAvatar(FVector2D(1,.5))!=INDEX_NONE)
            return Fail(TEXT("Backdrop or outside viewport selected an avatar"));
    }
    const auto& Probe=Probes[Step==10?0:Step];
    const int32 Expected=Pick(Probe.Point);
    if(!Mode->CharacterCatalog.Avatars.IsValidIndex(Expected) || Mode->CharacterCatalog.Avatars[Expected].Race!=Probe.Race ||
       Mode->CharacterCatalog.Avatars[Expected].Sex!=Probe.Sex)
        return Fail(FString::Printf(TEXT("Animated body no longer matches probe %d"),Step));
    const auto& Choice=Mode->CharacterCatalog.Avatars[Expected];
    auto& App=FSlateApplication::Get();
    const auto Window=App.FindWidgetWindow(CreatorView.ToSharedRef());
    if(!Window)return Fail(TEXT("Creator Slate window unavailable"));
    const FVector2D Absolute=CreatorView->GetCachedGeometry().LocalToAbsolute(Probe.Point);
    auto Path=App.LocateWindowUnderMouse(Absolute,{Window.ToSharedRef()},false);
    if(!Path.IsValid())return Fail(TEXT("Creator pointer outside hit-test grid"));
    const TSet<FKey> None,Down={EKeys::LeftMouseButton};
    App.RoutePointerMoveEvent(Path,FPointerEvent(0,Absolute,Absolute,None,FKey(),0,FModifierKeysState()),false);
    BuildCreatorLayout();
    const auto State=FAC2UILayout::Token(FAC2CharacterCatalog::RaceName(Choice.Race).ToLower()+
        (Choice.Sex==4096?TEXT("male"):TEXT("female")));
    if(HoveredAvatar!=Expected || CreatorLayout.States.FindRef(FAC2UILayout::Token(TEXT("RaceDescField")))!=State || PendingAvatar!=INDEX_NONE)
        return Fail(TEXT("Mouse hover did not update the matching native race/sex label and description"));
    if(Step==10)
    {
        App.RoutePointerDownEvent(Path,FPointerEvent(0,Absolute,Absolute,Down,EKeys::LeftMouseButton,0,FModifierKeysState()));
        App.RoutePointerUpEvent(Path,FPointerEvent(0,Absolute,Absolute,None,EKeys::LeftMouseButton,0,FModifierKeysState()));
        if(PendingAvatar!=Expected || Race!=Choice.Race || Sex!=Choice.Sex || Lineup->AvatarSelectionDuration()<=0)
            return Fail(TEXT("Mouse click did not choose the hovered Empyrean and start its native animation"));
    }
    UE_LOG(LogTemp,Display,TEXT("AC2 creator picking step %d: %s %s at %.0f,%.0f"),Step,
        *FAC2CharacterCatalog::RaceName(Choice.Race),Choice.Sex==4096?TEXT("male"):TEXT("female"),Absolute.X,Absolute.Y);
    return true;
}

bool SAC2CharacterUI::SmokeSelection(int32 Step,FString &Error)
{
    auto T=[](const TCHAR *N){return FAC2UILayout::Token(N);};
    auto Fail=[&](const TCHAR *Why){Error=Why;return false;};
    if (!Mode.IsValid() || Mode->InWorld() || !CreatorView) return Fail(TEXT("Frontend is not isolated from world"));
    auto Pointer=[&](FVector2D Absolute,bool Click)
    {
        auto &App=FSlateApplication::Get();
        const auto Window=App.FindWidgetWindow(CreatorView.ToSharedRef());
        if (!Window) return false;
        // Resolve through the rendered window's hit-test grid, including overlays and scale.
        auto Path=App.LocateWindowUnderMouse(Absolute,{Window.ToSharedRef()},false);
        if(!Path.IsValid())return false;
        const TSet<FKey> None,Down={EKeys::LeftMouseButton};
        App.RoutePointerMoveEvent(Path,FPointerEvent(0,Absolute,Absolute,None,FKey(),0,FModifierKeysState()),false);
        if (Click)
        {
            App.RoutePointerDownEvent(Path,FPointerEvent(0,Absolute,Absolute,Down,EKeys::LeftMouseButton,0,FModifierKeysState()));
            App.RoutePointerUpEvent(Path,FPointerEvent(0,Absolute,Absolute,None,EKeys::LeftMouseButton,0,FModifierKeysState()));
        }
        return true;
    };
    auto LocalPointer=[&](FVector2D P,bool Click){return Pointer(CreatorView->GetCachedGeometry().LocalToAbsolute(P),Click);};
    auto Button=[&](const TCHAR *Name,bool Click=true)
    {
        auto R=CreatorLayout.Bounds(Name);
        return R.Width()>0 && LocalPointer(FVector2D(R.Min)+FVector2D(R.Size())*.5,Click);
    };
    const auto &Characters=Mode->Characters.Characters;
    if (Step==0)
    {
        if (Characters.Num()<2 || !Selection.IsValid() || !Selection->Ready) return Fail(TEXT("Two native selection models required"));
        for (const auto &C:Characters)
            if (!CreatorLayout.Nodes.ContainsByPredicate([&](const auto &N){return N.Text==C.Name && N.Kind==T(TEXT("text")) && N.Parent!=INDEX_NONE;})) return Fail(TEXT("Character name missing from native list"));
        int32 Highlights=0;
        for(const auto& N:CreatorLayout.Nodes)if(N.Id==T(TEXT("list_box_item")))
        {
            const bool Selected=N.State==T(TEXT("highlight"));
            Highlights+=Selected;
            if(N.Attr(TEXT("font"))!=0x42000024 || N.Attr(TEXT("font_outline")) ||
                !FMath::IsNearlyEqual(N.Float(TEXT("font_color_green")),Selected?.1f:1.f) ||
                !N.Media.ContainsByPredicate([&](const auto& M){return M.Image==(Selected?0x410002f6u:0x4100225fu);}))
                return Fail(TEXT("Character list lost the retail font, selected ink or row artwork"));
        }
        if(Highlights!=1)return Fail(TEXT("Character list must highlight exactly one selected character"));
        const auto R=CreatorLayout.Bounds(TEXT("CharacterListBox"));
        const FString Before=Mode->Characters.ActiveId;
        LocalPointer(FVector2D(R.Max.X-1,R.Min.Y+10),false);BuildCreatorLayout();
        const auto* Tip=CreatorLayout.Find(0xd5a32d4d);
        if(CharacterAt(FVector2D(R.Max.X-1,R.Min.Y+10))!=Page || !Tip || !Tip->Text.Contains(Characters[Page].Name) ||
            Mode->Characters.ActiveId!=Before)return Fail(TEXT("Full-width row hover must identify its target without selecting it"));
        LocalPointer(FVector2D(R.Min)+FVector2D(20,80),true);
        if(Mode->Characters.ActiveId!=Before || CharacterAt(FVector2D(R.Min)+FVector2D(20,80))!=INDEX_NONE)
            return Fail(TEXT("Empty character-list space selected a character"));
        if(Selection->PickAvatar(FVector2D(-.01,.5))!=INDEX_NONE || Selection->PickAvatar(FVector2D(.02,.02))!=INDEX_NONE)
            return Fail(TEXT("Empty/outside scene space selected a character"));
        if(!Button(TEXT("CreateButton"),false))return Fail(TEXT("Create button not hit-testable"));
        BuildCreatorLayout();
        if(CreatorLayout.Find(TEXT("CreateButton"))->State!=T(TEXT("normal_rollover")))return Fail(TEXT("Create hover feedback missing"));
    }
    if(Step==1)
    {
        const auto R=CreatorLayout.Bounds(TEXT("CharacterListBox"));
        LocalPointer(FVector2D(R.Max.X-1,R.Min.Y+30),true);
        if(Mode->Characters.ActiveId!=Characters[1].Id)return Fail(TEXT("Mouse did not select second name"));
    }
    if(Step==2)
    {
        if(Selection->SelectionMoving() || Selection->SelectionIndex()!=1)return Fail(TEXT("Carousel did not finish rotating to second slot"));
        const FVector2D Point=Selection->AvatarPoint(0);
        if(Selection->PickAvatar(Point)!=0)return Fail(TEXT("First character cannot be picked in native scene"));
        const auto R=CreatorLayout.Bounds(TEXT("Viewport"));
        LocalPointer(FVector2D(R.Min)+Point*FVector2D(R.Size()),true);
        if(Mode->Characters.ActiveId!=Characters[0].Id)return Fail(TEXT("3D character click did not select first slot"));
    }
    if(Step==3)
    {
        if(Selection->SelectionMoving() || Selection->SelectionIndex()!=0)return Fail(TEXT("3D selection did not rotate carousel"));
        const auto R=CreatorLayout.Bounds(TEXT("Viewport"));
        LocalPointer(FVector2D(R.Min)+Selection->AvatarPoint(0)*FVector2D(R.Size()),false);BuildCreatorLayout();
        const auto* Tip=CreatorLayout.Find(0xd5a32d4d);
        if(!Tip || !Tip->Text.Contains(Characters[0].Name+TEXT(" (selected)")))return Fail(TEXT("Model hover did not identify the selected character"));
    }
    if(Step==4) {if(!Button(TEXT("OptionsButton")) || !ShowSelectionOptions)return Fail(TEXT("Options button did not open native panel"));}
    if(Step==5)
    {
        FVector2D P;
        if(!SelectionOptions || !SelectionOptions->OptionsClosePoint(P) || !Pointer(P,true) || ShowSelectionOptions)return Fail(TEXT("Options close mouse input failed"));
    }
    if(Step==6) {if(!Button(TEXT("CreditsButton")) || Screen!=EScreen::Credits)return Fail(TEXT("Credits button failed"));}
    if(Step==7)
    {
        if(CreditsText.IsEmpty())return Fail(TEXT("DAT credits text unavailable"));
        FSlateApplication::Get().ProcessKeyDownEvent(FKeyEvent(EKeys::Escape,FModifierKeysState(),0,false,0,0));
        if(Screen!=EScreen::Select)return Fail(TEXT("Credits did not return to selection"));
    }
    if(Step==8) {if(!Button(TEXT("DeleteButton")) || DeletePending.IsEmpty())return Fail(TEXT("Delete confirmation did not open"));}
    if(Step==9)
    {
        const FString Before=Mode->Characters.ActiveId;
        OnKeyDown(CreatorView->GetCachedGeometry(),FKeyEvent(EKeys::Down,FModifierKeysState(),0,false,0,0));
        if(Mode->Characters.ActiveId!=Before || DeletePending.IsEmpty())return Fail(TEXT("Arrow key changed the character behind delete confirmation"));
        if(!Button(TEXT("NoButton")) || !DeletePending.IsEmpty() || Characters.Num()!=2)return Fail(TEXT("Delete cancellation failed"));
    }
    if(Step==10) {if(!Button(TEXT("CreateButton")) || Screen!=EScreen::Create)return Fail(TEXT("Create button failed"));}
    if(Step==11) {if(!Button(TEXT("CancelButton")) || Screen!=EScreen::Select)return Fail(TEXT("Creation cancel failed"));}
    if(Step==12)
    {
        const int32 Index=Characters.IndexOfByPredicate([](const auto &C){return C.Name==TEXT("Controller Hero");});
        if(Index==INDEX_NONE)return Fail(TEXT("Combat fixture character missing"));
        SelectCharacter((Index+1)%Characters.Num());BuildCreatorLayout();
        const auto R=CreatorLayout.Bounds(TEXT("CharacterListBox"));
        const FVector2D Absolute=CreatorView->GetCachedGeometry().LocalToAbsolute(FVector2D(R.Min)+FVector2D(40,(Index-Page)*20+10));
        auto& App=FSlateApplication::Get();const auto Window=App.FindWidgetWindow(CreatorView.ToSharedRef());
        if(!Window)return Fail(TEXT("Selection window missing"));
        const auto Path=App.LocateWindowUnderMouse(Absolute,{Window.ToSharedRef()},false);
        // The focused selection run enters this previously unselected character.
        // The full creator run keeps its normal Enter readiness gate closed here.
        const bool SelectionOnly=FPlatformMisc::GetEnvironmentVariable(TEXT("AC2_SELECTION_SMOKE"))==TEXT("1");
        const bool Ready=Mode->CharacterDataReady;
        if(!SelectionOnly)Mode->CharacterDataReady=false;
        App.RoutePointerDoubleClickEvent(Path,FPointerEvent(0,Absolute,Absolute,{EKeys::LeftMouseButton},EKeys::LeftMouseButton,0,FModifierKeysState()));
        Mode->CharacterDataReady=Ready;
        if(Mode->Characters.ActiveId!=Characters[Index].Id)return Fail(TEXT("Double-click did not select the clicked character before entry"));
        if(!SelectionOnly)
        {
            Button(TEXT("EnterButton"),false);BuildCreatorLayout();
            if(CreatorLayout.Find(TEXT("EnterButton"))->State!=T(TEXT("normal_rollover")))return Fail(TEXT("Enter hover feedback missing"));
        }
    }
    // Submit the real creator's DAT choices. Pre-seeding characters with bridge
    // commands hid an incorrect start_area taken from the preview holding point.
    if(Step==13) {if(!Button(TEXT("CreateButton")) || Screen!=EScreen::Create)return Fail(TEXT("Create button failed"));}
    if(Step==14)
    {
        const int32 Index=Mode->CharacterCatalog.Avatars.IndexOfByPredicate([](const auto& A){return A.Race==1 && A.Sex==4096;});
        if(Index==INDEX_NONE || !Lineup.IsValid() || !Lineup->Ready)return Fail(TEXT("Creation lineup unavailable"));
        const FVector2D Point=Lineup->AvatarPoint(Index);
        if(Lineup->PickAvatar(Point)!=Index)return Fail(TEXT("Human avatar not pickable"));
        const auto R=CreatorLayout.Bounds(TEXT("AvatarSelectionViewport"));
        if(!LocalPointer(FVector2D(R.Min)+Point*FVector2D(R.Size()),true) || CreationStep!=0 || PendingAvatar!=Index || Race!=1 || Sex!=4096 || Lineup->AvatarSelectionDuration()<=0)
            return Fail(TEXT("Mouse did not select Human male for creation"));
    }
    if(Step==15)
    {
        if(CreationStep!=1 || PendingAvatar!=INDEX_NONE)return Fail(TEXT("Native avatar animation did not finish before modification"));
        const int32 Before=Appearance.FindRef(4);
        const auto* A=Mode->CharacterCatalog.Avatar(Race,Sex);
        const int32 Direction=A && Before+1<A->Choices.FindChecked(4).Num()?1:-1;
        if(!PreviewReady() || !Button(Direction>0?TEXT("SkinToneRightButton"):TEXT("SkinToneLeftButton")) || Appearance.FindRef(4)!=Before+Direction)
            return Fail(TEXT("Native skin-tone choice did not update"));
    }
    if(Step==16) {if(!Button(TEXT("NextButton")) || CreationStep!=2)return Fail(TEXT("Creator Next did not open naming"));}
    if(Step==17)
    {
        if(!NameEntry)return Fail(TEXT("Native name entry missing"));
        NameEntry->SetText(TEXT(""));
        const auto& G=NameEntry->GetCachedGeometry();
        if(!Pointer(G.LocalToAbsolute(G.GetLocalSize()*.5),true) || !NameEntry->HasKeyboardFocus())return Fail(TEXT("Name entry mouse focus failed"));
        auto& App=FSlateApplication::Get();
        for(TCHAR C:FString(TEXT("Created Hero")))App.ProcessKeyCharEvent(FCharacterEvent(C,FModifierKeysState(),0,false));
        if(DraftName!=TEXT("Created Hero"))return Fail(TEXT("Native name entry did not update creation request"));
    }
    if(Step==18) {if(!Button(TEXT("EnterButton")) || Mode->Network->IsSelection())return Fail(TEXT("Create confirmation did not submit to server"));}
    UE_LOG(LogTemp,Display,TEXT("AC2 selection pointer smoke step %d passed"),Step);
    return true;
}
