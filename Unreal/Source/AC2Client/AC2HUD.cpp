#include "AC2CharacterUI.h"
#include "AC2VR.h"
#include "AC2Explorer.h"
#include "AC2Cursor.h"
#include "Framework/Application/SlateApplication.h"
#include "AC2GameUI.h"
#include "AC2PortalSpace.h"
#include "Engine/GameViewportClient.h"
#include "AC2GameMode.h"
#include "Engine/Canvas.h"
#include "Engine/World.h"

void AAC2HUD::AddSurface(const TSharedRef<SWidget>& Widget, int32 Order)
{
    if (VR) VR->Add(Widget,Order);
    else if (auto* V=GetWorld()->GetGameViewport()) V->AddViewportWidgetContent(Widget,Order);
}
void AAC2HUD::RemoveSurface(const TSharedRef<SWidget>& Widget)
{
    if (VR) VR->Remove(Widget);
    else if (auto* V=GetWorld()->GetGameViewport()) V->RemoveViewportWidgetContent(Widget);
}
void AAC2HUD::Tick(float DeltaSeconds)
{
    Super::Tick(DeltaSeconds);
    if (VR) VR->Update(DeltaSeconds);
}
void AAC2HUD::BeginPlay()
{
    Super::BeginPlay();
    auto *M = GetWorld()->GetAuthGameMode<AAC2GameMode>();
    if (!M)
        return;
    if (auto *Viewport = GetWorld()->GetGameViewport())
    {
        SAssignNew(MouseCursor,SAC2Cursor).Directory(M->DatDirectory).Icon_Lambda([Weak=TWeakObjectPtr<AAC2HUD>(this)]() {
            if(!Weak.IsValid())return FAC2CursorIcon();
            const FVector2D Point=FSlateApplication::Get().GetCursorPos();
            if(Weak->CharacterUI && Weak->CharacterUI->IsOpen())return Weak->CharacterUI->CursorAt(Point);
            return Weak->GameUI?Weak->GameUI->CursorAt(Point):FAC2CursorIcon();
        });
        if(MouseCursor->Ready())
        {
            Viewport->SetUseSoftwareCursorWidgets(true);
            for(auto Type:{EMouseCursor::Default,EMouseCursor::Hand,EMouseCursor::TextEditBeam,
                EMouseCursor::GrabHand,EMouseCursor::GrabHandClosed,EMouseCursor::Crosshairs})
                Viewport->SetSoftwareCursorWidget(Type,MouseCursor);
        }
        VR=FAC2VR::Start(this);
        SAssignNew(GameUI, SAC2GameUI).Mode(M).VR(VR.IsValid());
        AddSurface(GameUI.ToSharedRef(), 10);
        PortalEffect=GetWorld()->SpawnActor<AAC2PortalSpace>(FVector(0,0,-20000000),FRotator::ZeroRotator);
        if(PortalEffect){PortalEffect->AddTickPrerequisiteActor(M);SAssignNew(PortalUI,SAC2PortalSpace).Effect(PortalEffect);AddSurface(PortalUI.ToSharedRef(),30);}
    }

}
void AAC2HUD::EndPlay(const EEndPlayReason::Type Reason)
{
    if(PortalUI)RemoveSurface(PortalUI.ToSharedRef());
    PortalUI.Reset();if(PortalEffect)PortalEffect->Destroy();PortalEffect=nullptr;
    if(auto* Viewport=GetWorld()->GetGameViewport())
        for(auto Type:{EMouseCursor::Default,EMouseCursor::Hand,EMouseCursor::TextEditBeam,
            EMouseCursor::GrabHand,EMouseCursor::GrabHandClosed,EMouseCursor::Crosshairs})
            if(Viewport->GetSoftwareCursorWidget(Type)==MouseCursor)
                Viewport->SetSoftwareCursorWidget(Type,TSharedPtr<SWidget>());
    MouseCursor.Reset();
    if (GameUI)
    {
        if (auto *Viewport = GetWorld()->GetGameViewport())
            RemoveSurface(GameUI.ToSharedRef());
        GameUI.Reset();
    }
    if (CharacterUI)
    {
        if (auto *Viewport = GetWorld()->GetGameViewport())
            RemoveSurface(CharacterUI.ToSharedRef());
        CharacterUI->Shutdown();
        CharacterUI.Reset();
    }
    if (VR) {VR->Stop(); VR.Reset();}
    Super::EndPlay(Reason);
}
void AAC2HUD::InitializeCharacterUI()
{
    if (CharacterUI)
        return;
    if (auto *M = GetWorld()->GetAuthGameMode<AAC2GameMode>())
        if (auto *Viewport = GetWorld()->GetGameViewport())
        {
            SAssignNew(CharacterUI, SAC2CharacterUI).Mode(M);
            AddSurface(CharacterUI.ToSharedRef(), 20);
        }
}
void AAC2HUD::DrawHUD()
{
    Super::DrawHUD();
    // Conceal the world behind the native login and character scenes.
    if (!Canvas) return;
    if (auto *Mode = GetWorld()->GetAuthGameMode<AAC2GameMode>(); Mode && !Mode->InWorld())
        DrawRect(FLinearColor::Black, 0, 0, Canvas->SizeX, Canvas->SizeY);
    else if (const auto* Explorer=Cast<AAC2Explorer>(GetOwningPawn()))
    {
        // SceneTool draws the camera flash over the world, below the UI.
        const auto& Color=Explorer->CameraEffects.Flash;
        if(Color.A>0)DrawRect(Color,0,0,Canvas->SizeX,Canvas->SizeY);
    }
}
