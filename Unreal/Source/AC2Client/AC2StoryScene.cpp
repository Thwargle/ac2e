#include "AC2StoryScene.h"
#include "AC2Audio.h"
#include "AC2Explorer.h"
#include "AC2GameMode.h"
#include "Engine/GameViewportClient.h"
#include "Engine/Texture2D.h"
#include "Engine/World.h"
#include "Framework/Application/SlateApplication.h"
#include "Widgets/Images/SImage.h"
#include "Widgets/Layout/SBorder.h"
#include "Widgets/Layout/SBox.h"
#include "Widgets/Layout/SScaleBox.h"
#include "Widgets/SOverlay.h"
#include "Widgets/SBoxPanel.h"
#include "Widgets/Text/STextBlock.h"
#if WITH_DEV_AUTOMATION_TESTS
#include "Engine/Engine.h"
#include "Misc/AutomationTest.h"
#if WITH_EDITOR
#include "Slate/WidgetRenderer.h"
#include "Engine/TextureRenderTarget2D.h"
#include "RenderingThread.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#endif
#endif

class SAC2StoryScene : public SCompoundWidget
{
    friend class FAC2MenhirPresentationTest;
public:
    SLATE_BEGIN_ARGS(SAC2StoryScene) {}
        SLATE_ARGUMENT(UWorld*, World)
        SLATE_ARGUMENT(FString, Directory)
        SLATE_ARGUMENT(TArray<FAC2StoryFrame>, Frames)
        SLATE_EVENT(FSimpleDelegate, OnDone)
    SLATE_END_ARGS()

    void Construct(const FArguments& Args)
    {
        World = Args._World;
        Frames = Args._Frames;
        OnDone = Args._OnDone;
        FString Error;
        if (!Library.Open(Args._Directory, Error))
        {
            UE_LOG(LogTemp, Warning, TEXT("AC2 story assets: %s"), *Error);
            return;
        }
        for (const FAC2StoryFrame& Frame : Frames)
        {
            if (!(Frame.Tracks & 1) || !Frame.Video || Images.Contains(Frame.Video)) continue;
            if (UTexture2D* Texture = Library.Texture(Frame.Video,true))
            {
                FSlateBrush& Brush = Images.Add(Frame.Video);
                Brush.SetResourceObject(Texture);
                Brush.ImageSize = FVector2D(Texture->GetSizeX(), Texture->GetSizeY());
            }
            else if (Frame.Video == 0x4100a865)
            {
                UE_LOG(LogTemp, Display, TEXT("Drudge closing picture unavailable in this DAT, retaining the previous picture"));
            }
            else UE_LOG(LogTemp, Warning, TEXT("AC2 story picture %08X is unavailable"), Frame.Video);
        }
        // StoryField1/2 in layout 22000005 use an 800 x 600 canvas. Each has a
        // 450-pixel image area and the subtitle occupies the bottom 75 pixels.
        ChildSlot
        [
            SNew(SBorder).Padding(0).BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
            .BorderBackgroundColor(FLinearColor::Black)
            [
                SNew(SScaleBox).Stretch(EStretch::ScaleToFit)
                [
                    SNew(SBox).WidthOverride(800).HeightOverride(600)
                    [
                        SNew(SVerticalBox)
                        + SVerticalBox::Slot().AutoHeight().Padding(0,75,0,0)
                        [
                            SNew(SBox).HeightOverride(450)
                            [
                                SNew(SOverlay)
                                + SOverlay::Slot()[SAssignNew(OldImage,SImage).Image(nullptr)]
                                + SOverlay::Slot()[SAssignNew(NewImage,SImage).Image(nullptr)]
                            ]
                        ]
                        + SVerticalBox::Slot().FillHeight(1).VAlign(VAlign_Center)
                        [
                            SAssignNew(Caption,STextBlock).Justification(ETextJustify::Center)
                            .ColorAndOpacity(FLinearColor::White).WrapTextAt(790)
                        ]
                    ]
                ]
            ]
        ];
        SetCursor(EMouseCursor::None);
        if (Ready())
        {
            if (auto* Audio = FAC2Audio::Get(World.Get()))
            {
                Audio->SetStoryPlaying(true);
                OwnsAudio = true;
            }
            Advance();
        }
    }

    virtual ~SAC2StoryScene() override { Stop(); }
    bool Ready() const { return !Frames.IsEmpty() && !Images.IsEmpty() && Caption.IsValid(); }
    virtual bool SupportsKeyboardFocus() const override { return true; }
    virtual FReply OnKeyDown(const FGeometry&, const FKeyEvent& Event) override
    {
        if (Event.GetKey() == EKeys::Escape && !Event.IsRepeat()) Complete();
        return FReply::Handled();
    }
    virtual FReply OnKeyUp(const FGeometry&, const FKeyEvent&) override { return FReply::Handled(); }
    virtual FReply OnMouseButtonDown(const FGeometry&, const FPointerEvent&) override { return FReply::Handled(); }
    virtual FReply OnMouseButtonUp(const FGeometry&, const FPointerEvent&) override { return FReply::Handled(); }

    virtual void Tick(const FGeometry& Geometry, double Now, float Delta) override
    {
        SCompoundWidget::Tick(Geometry, Now, Delta);
        if (Done || !Ready()) return;
        double Elapsed = Delta;
        while (Elapsed >= Remaining)
        {
            // Keep the time spent on this image across caption-only frames.
            // Advance resets the fade only when it installs a new picture.
            Fade = FMath::Min(Fade + float(Remaining), 1.f);
            Elapsed -= Remaining;
            if (NextFrame == Frames.Num()) { Complete(); return; }
            Advance();
        }
        Remaining -= Elapsed;
        Fade = FMath::Min(Fade + float(Elapsed), 1.f);
        NewImage->SetRenderOpacity(Fade);
        if (Music && MusicId)
            if (auto* Audio = FAC2Audio::Get(World.Get()); Audio && Audio->StoryTrackFinished(Music))
                Music = Audio->ChangeStoryTrack(0, MusicId, true);
    }

    void Stop()
    {
        Done = true;
        if (OwnsAudio)
        {
            if (auto* Audio = FAC2Audio::Get(World.Get())) Audio->SetStoryPlaying(false);
            OwnsAudio = false;
        }
        Voice = Music = 0;
    }
private:
    void Complete()
    {
        if (Done) return;
        Stop();
        const auto Callback = OnDone;
        Callback.ExecuteIfBound();
    }
    void Advance()
    {
        const auto& Frame = Frames[NextFrame++];
        // A missing illustration must not replace a valid brush with null.
        // Preserve an explicit zero (clear), and advance the other tracks.
        if ((Frame.Tracks & 1) && ImageId != Frame.Video && (!Frame.Video || Images.Contains(Frame.Video)))
        {
            OldImage->SetImage(Images.Find(ImageId));
            ImageId = Frame.Video;
            NewImage->SetImage(Images.Find(ImageId));
            Fade = 0;
            NewImage->SetRenderOpacity(0);
        }
        if (Frame.Tracks & 16) Caption->SetText(FText::FromString(Frame.Subtitle));
        if (auto* Audio = FAC2Audio::Get(World.Get()))
        {
            if (Frame.Tracks & 2)
            {
                MusicId = Frame.Audio;
                Music = Audio->ChangeStoryTrack(Music, MusicId, true);
            }
            if (Frame.Tracks & 4)
            {
                Voice = Audio->ChangeStoryTrack(Voice, Frame.Voice, false);
            }
        }
        Remaining = Frame.Duration < 0 ? 5.0 : Frame.Duration;
    }
    FAC2AssetLibrary Library;
    TWeakObjectPtr<UWorld> World;
    TMap<uint32,FSlateBrush> Images;
    TArray<FAC2StoryFrame> Frames;
    TSharedPtr<SImage> OldImage, NewImage;
    TSharedPtr<STextBlock> Caption;
    FSimpleDelegate OnDone;
    int32 NextFrame = 0;
    double Remaining = 0;
    float Fade = 0;
    uint32 ImageId = 0, Voice = 0, MusicId = 0, Music = 0;
    bool Done = false, OwnsAudio = false;
};

void AAC2Explorer::BeginShardOrbit(TFunction<bool(FVector&, FVector&)> CameraSockets, double Duration)
{
    if (ShardScene || !CameraSockets || !GetWorld()) return;
    ShardCameraSockets = MoveTemp(CameraSockets);
    ShardCameraUntil = GetWorld()->GetTimeSeconds() + Duration;
}

bool AAC2Explorer::PlayShardScene(const TArray<FAC2StoryFrame>& Frames, TFunction<void()> OnFinished)
{
    auto* Viewport = GetWorld() ? GetWorld()->GetGameViewport() : nullptr;
    auto* Mode = GetWorld() ? GetWorld()->GetAuthGameMode<AAC2GameMode>() : nullptr;
    auto* PC = Cast<APlayerController>(GetController());
    if (!Viewport || !Mode || !PC || !FSlateApplication::IsInitialized() || Frames.IsEmpty() || ShardScene)
        return false;

    ShardCameraSockets = nullptr;
    SAssignNew(ShardScene,SAC2StoryScene).World(GetWorld())
        .Directory(AC2::ResolveDatDirectory(Mode->DatDirectory)).Frames(Frames)
        .OnDone(FSimpleDelegate::CreateWeakLambda(this,[this]{FinishShardScene(true);}));
    if (!ShardScene->Ready()) { ShardScene.Reset(); return false; }
    ShardCompleted = MoveTemp(OnFinished);
    ShardViewport = Viewport;
    ShardController = PC;
    ShardPreviousFocus = FSlateApplication::Get().GetKeyboardFocusedWidget();
    PC->FlushPressedKeys();
    PC->SetIgnoreMoveInput(true);
    PC->SetIgnoreLookInput(true);
    if (auto* H=Cast<AAC2HUD>(PC->GetHUD())) H->AddSurface(ShardScene.ToSharedRef(),45);
    else Viewport->AddViewportWidgetContent(ShardScene.ToSharedRef(), 45);
    FSlateApplication::Get().SetKeyboardFocus(ShardScene);
    return true;
}

void AAC2Explorer::FinishShardScene(bool Notify)
{
    if (!ShardScene) return;
    auto Widget = MoveTemp(ShardScene);
    Widget->Stop();
    const bool RestoreFocus = FSlateApplication::IsInitialized() && Widget->HasKeyboardFocus();
    if (auto* H=ShardController.IsValid()?Cast<AAC2HUD>(ShardController->GetHUD()):nullptr) H->RemoveSurface(Widget.ToSharedRef());
    else if (auto* Viewport = ShardViewport.Get()) Viewport->RemoveViewportWidgetContent(Widget.ToSharedRef());
    if (auto* PC = ShardController.Get())
    {
        PC->SetIgnoreMoveInput(false);
        PC->SetIgnoreLookInput(false);
    }
    if (RestoreFocus)
    {
        auto Focus = ShardPreviousFocus.Pin();
        auto& App = FSlateApplication::Get();
        if (Focus && Focus->GetVisibility().IsVisible()) App.SetKeyboardFocus(Focus);
        else App.SetAllUserFocusToGameViewport();
    }
    ShardPreviousFocus.Reset();
    ShardViewport.Reset();
    ShardController.Reset();
    auto Callback = MoveTemp(ShardCompleted);
    if (Notify && Callback) Callback();
}

void AAC2Explorer::CancelShardPresentation()
{
    ShardCameraSockets = nullptr;
    FinishShardScene(false);
}

#if WITH_DEV_AUTOMATION_TESTS
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FAC2MenhirPresentationTest, "AC2.Data.MenhirPresentation",
    EAutomationTestFlags::EditorContext | EAutomationTestFlags::EngineFilter)
bool FAC2MenhirPresentationTest::RunTest(const FString&)
{
    const FString Directory = AC2::ResolveDatDirectory(TEXT("../Asheron's Call 2 - Legions"));
    FAC2DatArchive Portal, English;
    FString Error;
    if (!TestTrue(TEXT("Open selected portal and English archives"),
        Portal.Open(Directory/TEXT("portal.dat"),1,Error) && English.Open(Directory/TEXT("local_English.dat"),3,Error)))
        return false;
    // The same Menhir pictures and narration have different DIDs in Icefire's DAT.
    TArray<uint8> Bytes;
    if (!TestTrue(TEXT("Identify the stock or alternate build"), Portal.Read(0x410064fa,Bytes,Error) && Bytes.Num() >= 24))
        return false;
    const bool Stock = AC2::U32(Bytes.GetData()+16) == 500;
    const uint32 Black = Stock ? 0x4100497d : 0x410049e6;
    const uint32 Art = Stock ? 0x410064fa : 0x41004acd;
    const uint32 Voice = Stock ? 0x2c000311 : 0x2c000190;
    const uint32 Wave = Stock ? 0x61000033 : 0x61000021;
    TestTrue(TEXT("Narrator descriptor resolves to the native localized voice recording"),
        Portal.Read(Voice,Bytes,Error) && Bytes.Num() == 24 && AC2::U32(Bytes.GetData()+20)==Wave &&
        English.Read(Wave,Bytes,Error) && Bytes.Num() > 1000000 && FMemory::Memcmp(Bytes.GetData()+8,"RIFF",4)==0);
    const auto Init = UWorld::InitializationValues().AllowAudioPlayback(false).RequiresHitProxies(false)
        .CreateNavigation(false).CreateAISystem(false).ShouldSimulatePhysics(false).CreateFXSystem(false);
    auto* World = UWorld::CreateWorld(EWorldType::Game,false,NAME_None,nullptr,true,ERHIFeatureLevel::Num,&Init);
    GEngine->CreateNewWorldContext(EWorldType::Game).SetCurrentWorld(World);
    auto* Actor = World->SpawnActor<AActor>();
    auto* Root = NewObject<USceneComponent>(Actor);
    Actor->SetRootComponent(Root);
    Root->RegisterComponent();
    {
        FAC2AssetLibrary Shard;
        if (TestTrue(TEXT("Shard has its native activation motion"), Shard.Open(Directory,Error) &&
            Shard.DrawModel(0x1f00031c,Actor,Root) && Shard.PlayBehavior(0x410000a5)))
        {
            TestTrue(TEXT("Camera motion lasts the authored ten seconds"),
                FMath::IsNearlyEqual(Shard.BehaviorDuration(0x410000a5),10.4167f,.05f));
            FTransform Eye, Target;
            Shard.Animate(0,0);
            if (TestTrue(TEXT("Native camera eye and target sockets resolve"),
                Shard.AnimatedHoldingLocation(0x40000004,Eye) && Shard.AnimatedHoldingLocation(0x40000005,Target)))
            {
                const FVector FirstEye = Eye.GetLocation();
                const FVector FirstDirection = (Target.GetLocation()-FirstEye).GetSafeNormal();
                double MaxMotion = 0;
                double MinDirectionDot = 1;
                for (int32 Frame = 1; Frame <= 600; ++Frame)
                {
                    Shard.Animate(Frame/60.f,0);
                    Shard.AnimatedHoldingLocation(0x40000004,Eye);
                    Shard.AnimatedHoldingLocation(0x40000005,Target);
                    MaxMotion = FMath::Max(MaxMotion,FVector::Distance(FirstEye,Eye.GetLocation()));
                    MinDirectionDot = FMath::Min(MinDirectionDot,FVector::DotProduct(FirstDirection,
                        (Target.GetLocation()-Eye.GetLocation()).GetSafeNormal()));
                }
                AddInfo(FString::Printf(TEXT("Authored camera travels %.1f cm from start; minimum heading dot %.3f"),MaxMotion,MinDirectionDot));
                TestTrue(TEXT("Camera moves and turns during the activation"), MaxMotion > 100 && MinDirectionDot < .9);
            }
        }
        // First three native video, voice, subtitle and duration masks. Frame three keeps the prior subtitle.
        TArray<FAC2StoryFrame> Frames{{Black,0,Voice,21,3,TEXT("Opening")},{Art,0,0,17,3,TEXT("Menhir")},
                                     {Art+1,0,0,1,5,{}}};
        int32 Completions = 0;
        auto BuildWidget = [&] { return SNew(SAC2StoryScene).World(World).Directory(Directory).Frames(Frames)
            .OnDone(FSimpleDelegate::CreateLambda([&]{ ++Completions; })); };
        auto Scene = BuildWidget();
        if (TestTrue(TEXT("Native scene assets prepared for Slate"),Scene->Ready()))
        {
            const FGeometry Geometry;
            auto Advance = [&](float Seconds){ Scene->Tick(Geometry,0,Seconds); };
            Advance(3.25f);
            Scene->SlatePrepass(1.f);
            const auto* Picture = Scene->Images.Find(Scene->ImageId);
            const auto* Texture = Picture ? Cast<UTexture2D>(Picture->GetResourceObject()) : nullptr;
            TestTrue(TEXT("Native full-size artwork replaces the opening black image"),
                Texture && Scene->ImageId==Art && Texture->GetSizeX()==800 && Texture->GetSizeY()==450 &&
                Scene->NewImage->GetDesiredSize().Equals(FVector2D(800,450)));
            TestTrue(TEXT("New picture blends from the previous picture"),FMath::IsNearlyEqual(Scene->NewImage->GetRenderOpacity(),.25f,.001f));
#if WITH_EDITOR
            if (FParse::Param(FCommandLine::Get(), TEXT("AC2StoryRender")))
            {
                Advance(.75f);
                FWidgetRenderer Renderer(true);
                TStrongObjectPtr<UTextureRenderTarget2D> Target(NewObject<UTextureRenderTarget2D>());
                Target->InitCustomFormat(800,600,PF_B8G8R8A8,true);
                Target->UpdateResourceImmediate(true);
                Renderer.DrawWidget(Target.Get(),Scene,FVector2D(800,600),0.f);
                FlushRenderingCommands();
                TArray<FColor> Pixels;
                FReadSurfaceDataFlags Flags;
                Flags.SetLinearToGamma(false);
                if (TestTrue(TEXT("Read the cutscene as displayed by Slate"),
                    Target->GameThread_GetRenderTargetResource()->ReadPixels(Pixels,Flags) && Pixels.Num()==800*600))
                {
                    // The first Menhir illustration has a golden highlight at (60,260).
                    // Its bright red, warm green, and darker blue distinguish the actual artwork from an empty brush.
                    const FColor Highlight = Pixels[(75+260)*800+60];
                    TestTrue(TEXT("The first Menhir illustration is visible in the native frame"),
                        Highlight.R>150 && Highlight.G>90 && Highlight.B+25<Highlight.G);
                    const FColor Letterbox = Pixels[30*800+60];
                    TestTrue(TEXT("Black border above the illustration"), Letterbox.R<3 && Letterbox.G<3 && Letterbox.B<3);
                }
            }
#endif
            Advance(3);
            TestEqual(TEXT("Unchanged subtitle survives the next image"),Scene->Caption->GetText().ToString(),FString(TEXT("Menhir")));
            Advance(5);
            Advance(1);
            TestEqual(TEXT("Natural completion fires once"),Completions,1);
            Scene = BuildWidget();
            FKeyEvent Escape(EKeys::Escape,FModifierKeysState(),0,false,0,0);
            Scene->OnKeyDown(Geometry,Escape);
            Scene->OnKeyDown(Geometry,Escape);
            Advance(20);
            TestEqual(TEXT("Skip completes immediately and only once"),Completions,2);
            Scene->Stop();
        }

        // Read the installed scene, including the build-specific picture IDs.
        // Verify the voice lookup independently of the audio-disabled test world.
        if (TestTrue(TEXT("Open story master"), Portal.Read(0x70001a87,Bytes,Error)))
        {
            auto CheckScene = [&](uint32 SceneId, uint32 NameKey, int32 Count, double Duration, uint32 WaveId)
            {
                Frames.Reset();
                const int32 Before = Completions;
                double Total = 0;
                for (int32 Offset = 4; Offset + 36 + Count*48 <= Bytes.Num(); Offset += 4)
                {
                    const uint8* Info = Bytes.GetData()+Offset;
                    if (AC2::U32(Info-4)!=0xffff00a3 || AC2::U32(Info)!=SceneId ||
                        AC2::U32(Info+4)!=NameKey || AC2::U32(Info+32)!=uint32(Count)) continue;
                    for (int32 Index = 0; Index < Count; ++Index)
                    {
                        const uint8* Key = Info+36+Index*48;
                        auto& Frame = Frames.AddDefaulted_GetRef();
                        FMemory::Memcpy(&Frame.Duration, Key+8, sizeof(double));
                        Total += Frame.Duration;
                        Frame.Video = AC2::U32(Key+16);
                        Frame.Tracks = AC2::U32(Key+44);
                        Frame.Voice = AC2::U32(Key+24);
                        if (!Index)
                        {
                            TArray<uint8> Sound;
                            TestTrue(TEXT("Local Expansion narration is available"),
                                (Frame.Tracks & 4) && Portal.Read(Frame.Voice,Sound,Error) && Sound.Num()==24 &&
                                AC2::U32(Sound.GetData()+20)==WaveId && English.Read(WaveId,Sound,Error) &&
                                Sound.Num()>1000000 && FMemory::Memcmp(Sound.GetData()+8,"RIFF",4)==0);
                        }
                        // Frames without a text track keep the last caption, just
                        // as caption-only keyframes hold the current picture.
                        if (Frame.Tracks & 16) Frame.Subtitle = FString::FromInt(Index+1);
                        else if (Index) Frame.Subtitle = Frames[Index-1].Subtitle;
                    }
                    break;
                }
                TestEqual(TEXT("Expansion frame count"),Frames.Num(),Count);
                TestTrue(TEXT("Expansion scene duration"),FMath::IsNearlyEqual(Total,Duration,0.00001));
                Scene = BuildWidget();
                if (TestTrue(TEXT("Expansion story prepared"),Scene->Ready()))
                {
                    const FGeometry Geometry;
                    // Sample inside each frame. Tick receives a float delta but
                    // the DAT uses doubles (e.g. 3.6 rounds down as a float).
                    Scene->Tick(Geometry,0,.01f);
                    uint32 ExpectedPicture = 0;
                    for (const auto& Frame : Frames)
                    {
                        if (!(Frame.Tracks & 1))
                            TestTrue(TEXT("Caption holds prior image"), !Frame.Video && ExpectedPicture != 0);
                        else if (Scene->Images.Contains(Frame.Video))
                            ExpectedPicture = Frame.Video;
                        else
                        {
                            TestTrue(TEXT("Only the absent stock Drudge ending can use the prior illustration"),
                                Stock && SceneId==0x40000068 && Frame.Video==0x4100a865 &&
                                ExpectedPicture==0x4100a784 && Scene->Images.Contains(ExpectedPicture));
                            TestEqual(TEXT("Previous brush stays visible"),Scene->NewImage->GetRenderOpacity(),1.f);
                        }
                        TestEqual(TEXT("Active picture"), Scene->ImageId, ExpectedPicture);
                        TestEqual(TEXT("Active caption"), Scene->Caption->GetText().ToString(),Frame.Subtitle);
                        Scene->Tick(Geometry,0,float(Frame.Duration));
                    }
                    Scene->Tick(Geometry,0,1.f);
                    TestEqual(TEXT("Expansion completion fires once"),Completions,Before+1);
                    Scene = BuildWidget();
                    Scene->OnKeyDown(Geometry,FKeyEvent(EKeys::Escape,FModifierKeysState(),0,false,0,0));
                    Scene->Tick(Geometry,0,120.f);
                    TestEqual(TEXT("Expansion skip completes once"),Completions,Before+2);
                    Scene->Stop();
                }
            };
            CheckScene(0x40000067,0xdebef74e,33,94.5,Stock ? 0x61000051 : 0x61000022);
            CheckScene(0x40000068,0xf016863c,25,104.5,Stock ? 0x61000052 : 0x61000023);
            if (TestTrue(TEXT("Open vault story master"),Portal.Read(0x70001a86,Bytes,Error)))
                CheckScene(0x4000000b,0xd41385e2,15,91.5,Stock ? 0x61000006 : 0x6100001c);
        }
    }
    Actor->Destroy();
    World->DestroyWorld(false);
    GEngine->DestroyWorldContext(World);
    return true;
}
#endif
