#pragma once
#include "CoreMinimal.h"
#include "Components/StereoLayerComponent.h"
#include "Framework/Application/IInputProcessor.h"
#include "AC2VRCombat.h"
#include "AC2VR.generated.h"

class AAC2Explorer;
class AAC2HUD;
class AAC2PlayerController;
class AAC2GameMode;
class FWidgetRenderer;
class SVirtualWindow;
class SOverlay;
class SAC2VRPanel;
class UTextureRenderTarget2D;

UCLASS(Transient)
class UAC2VRLayer : public UStereoLayerComponent
{
    GENERATED_BODY()
public:
    UAC2VRLayer();
};

namespace AC2VR
{
    constexpr int Width=1280, Height=960, Top=80, Bottom=880;
    enum EButton { X, Y, A, B, LeftStick, RightStick, LeftGrip, RightGrip, LeftTrigger, RightTrigger, Menu, Count };
    struct FControl { const TCHAR* Key; const TCHAR* Label; const TCHAR* Default; };
    extern const FControl Controls[Count];
    struct FCommand { FName Id; FString Label; };
    const TArray<FCommand>& Commands();
    struct FSettings
    {
        FName Actions[Count];
        int32 Size=1, Speed=3, DrawLength=60;
        bool Motion=true;
        bool Smooth=false, Swap=false, Head=true, Walk=false, Left=false, First=false;
        FSettings();
        void Load(const FString& Ini);
        void Save(const FString& Ini) const;
        void Cycle(int32 Button,int32 Step);
        FVector2D Dimensions() const;
    };
    struct FTurn
    {
        bool Armed=true;
        double Step(double Axis,double Seconds,bool Smooth);
    };
    struct FButtonState
    {
        bool Digital=false, Analog=false, Down=false;
        bool Update(bool FromAxis, float Value);
    };
    bool Project(const FTransform& Panel,FVector2D Dimensions,FVector Origin,FVector Ray,FVector2D& Pixel);
    FVector2D Stick(FVector2D Raw);
}

// Single local player. All interaction goes through existing Slate controls and AC2 commands.
class FAC2VR : public IInputProcessor, public TSharedFromThis<FAC2VR>
{
public:
    static TSharedPtr<FAC2VR> Start(AAC2HUD* Owner);
    void Stop();
#if WITH_EDITOR
    void Smoke();
#endif
    void Add(const TSharedRef<SWidget>& Widget,int32 Order);
    void Remove(const TSharedRef<SWidget>& Widget);
    void Update(float Delta);
    void Tick(float,FSlateApplication&,TSharedRef<ICursor>) override {}
    bool HandleKeyDownEvent(FSlateApplication&,const FKeyEvent&) override;
    bool HandleKeyUpEvent(FSlateApplication&,const FKeyEvent&) override;
    bool HandleAnalogInputEvent(FSlateApplication&,const FAnalogInputEvent&) override;
    bool HandleMouseButtonDownEvent(FSlateApplication&,const FPointerEvent&) override;
    bool HandleMouseButtonUpEvent(FSlateApplication&,const FPointerEvent&) override;
    bool HandleMouseButtonDoubleClickEvent(FSlateApplication&,const FPointerEvent&) override;
    bool HandleMouseWheelOrGestureEvent(FSlateApplication&,const FPointerEvent&,const FPointerEvent*) override;
    const TCHAR* GetDebugName() const override {return TEXT("AC2 OpenXR");}
private:
    friend class SAC2VRPanel;
    enum class EPage { Closed, Views, Comfort, Bindings, Shortcuts, Cameras, Weapons };
    AAC2HUD* HUD=nullptr;
    AAC2PlayerController* PC=nullptr;
    AAC2GameMode* Mode=nullptr;
    TWeakObjectPtr<AAC2Explorer> Player;
    TWeakObjectPtr<USceneComponent> Base;
    TWeakObjectPtr<UAC2VRLayer> Layer;
    FWidgetRenderer* Renderer=nullptr;
    TStrongObjectPtr<UTextureRenderTarget2D> Texture;
    TSharedPtr<SVirtualWindow> Window;
    TSharedPtr<SOverlay> Retail;
    TSharedPtr<SAC2VRPanel> Panel;
    TSharedPtr<SWidget> PreviewImage;
    TSharedPtr<class SScaleBox> PreviewRoot;
    TSet<const SWidget*> Popups;
    FSlateBrush PreviewBrush;
    AC2VR::FSettings Settings;
    AC2VR::FTurn Turn;
    AC2VR::FButtonState States[AC2VR::Count];
    FName Held[AC2VR::Count];
    FVector2D Sticks[2]={FVector2D::ZeroVector,FVector2D::ZeroVector};
    FVector2D Velocity=FVector2D::ZeroVector;
    FTransform Surface;
    FVector Head=FVector::ZeroVector;
    FRotator Look=FRotator::ZeroRotator;
    struct FAim
    {
        FVector Origin=FVector::ZeroVector, Direction=FVector::ForwardVector;
        FVector2D Pixel=FVector2D(-1,-1);
        bool Valid=false, OnPanel=false, Tracked=false;
    } Aim[2];
    bool Preview=false, Centered=false, InWorld=false, Keyboard=false, Shift=false, KeyboardTop=false;
    bool PageTwo=false, WasActive=true, HadPose=false;
    int32 Hand=1, Drag=INDEX_NONE, Modal=0;
    FKey DragKey, LastKey;
    EPage Page=EPage::Closed;
    double LastClick=-1, ScrollAt=0, CheckAimAt=0;
    FString PointedName;
    FVector2D LastPoint=FVector2D(-1,-1), ClickPoint=FVector2D(-1,-1);
    FString LastTarget;
    AC2VR::FGrip Grip[2];
    AC2VR::FStroke Stroke[2];
    AC2VR::FWeapon Weapon[2];
    FString Equipped[2];
    // Model extents are sampled once per equipped visual, in item space.
    struct FShape
    {
        TWeakObjectPtr<AActor> Actor;
        FQuat Alignment=FQuat::Identity;
        FVector Handle=FVector::ZeroVector;
        double Reach=0;
    } Shape[2];
    double Reach(int Slot) const;
    void FitWeapon(int Slot);
    AC2VR::FDraw Draw;
    int32 ThrowButton=INDEX_NONE;
    double HoldTime=0,MessageUntil=0;
    FString Feedback;
    uint32 Spell=0;
    TWeakObjectPtr<class ULineBatchComponent> Cues;
    FTransform WeaponFrame() const;
    bool CanFight() const;
    FVector Direction(int Index) const;
    bool ClearPath(const FTransform& Frame,FVector To) const;
    bool CheckEquipment();
    void CancelWeapons();
    void TickWeapons(double Delta);
    void WeaponButton(int32 Button,bool Down);
    void Strike(const FString& Target,bool Basic=true);
    void Fire(FVector Origin,FVector Direction,bool Magic);
    void Message(const FString& Line);
    FString WeaponStatus() const;
    TArray<uint32> SpellList(bool BarOnly=false) const;
    void CycleSpell(int Step);
    bool TriggerWeapon(int32 Button,int32 Index) const;
    bool PoseWeapon(const FString& Id,FVector Scale,FTransform& Socket) const;
    friend class FAC2Network;
    void Center();
    void Track();
    void Move(float Delta);
    FName Preset;
    void SetView(FName Id);
    void PlaceView();
    void Point(int32 Index);
    void Pointer(FKey Key,bool Down,int32 Index);
    void Route(FVector2D Point,FKey Key=EKeys::Invalid,bool Down=false,float Wheel=0,bool Twice=false);
    void Release();
    void CancelDrag();
    void ResetInput();
    bool Blocked() const;
    bool Gameplay() const;
    bool Input(FKey Key,float Value,bool Axis);
    void Do(FName Action,int32 Index);
    void Menu(EPage Next);
    int32 ShortcutLabels(TArray<FString>& Labels) const;
    void OpenKeyboard();
    void Type(const FString& Key);
    void Save();
    int32 Choosing=INDEX_NONE, CommandPage=0;
    const FSlateBrush* Art(uint32 Id) const;
    const FSlateBrush* Icon(FName Action) const;
};
