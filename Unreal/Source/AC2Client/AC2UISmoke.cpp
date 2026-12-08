#include "AC2GameMode.h"
#include "AC2WorldGrid.h"
#include "AC2CharacterUI.h"
#include "AC2GameUI.h"
#include "AC2Explorer.h"
#include "Engine/World.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#include "UnrealClient.h"
#if WITH_EDITOR
#include "ShaderCompiler.h"
#endif

// Rendering diagnostics use a transient avatar without a server account or disk save.
bool AAC2GameMode::StartSmokeAvatar(FString& Error)
{
    if (Network || !(bUISmoke || bMapSmoke || bControllerSmoke))
        return false;
    const auto* Avatar = CharacterCatalog.Avatar(1, 4096);
    auto* PC = GetWorld()->GetFirstPlayerController();
    auto* Pawn = PC ? Cast<AAC2Explorer>(PC->GetPawn()) : nullptr;
    if (!Avatar || !Pawn)
    {
        Error = TEXT("Missing human avatar or pawn for the rendering test.");
        return false;
    }
    FAC2CharacterProfile Preview;
    Preview.Id = TEXT("render-preview");
    Preview.Name = TEXT("UI Adventurer");
    Preview.Appearance = Avatar->Defaults();
    if (const auto* Items = CharacterCatalog.Starters.Find(Avatar->Race))
    {
        for (uint32 Id : *Items)
            Preview.Items.Add({Id, 0, Preview.Items.Num()});
        for (int32 Index = 0; Index < Preview.Items.Num(); ++Index)
        {
            const auto* Item = CharacterCatalog.Items.Find(Preview.Items[Index].Definition);
            if (Item && Item->StartsEquipped && !Preview.Equip(Index, CharacterCatalog, Error))
                return false;
        }
    }
    if (!Pawn->ApplyAvatar(Avatar->Physics, Preview.Height, Preview.Build,
        Avatar->Resolve(Preview.Appearance, Preview.ClothingMask(CharacterCatalog))))
    {
        Error = TEXT("Could not render the test avatar.");
        return false;
    }
    Characters.ActiveId = Preview.Id;
    Characters.Characters.Reset();
    Characters.Characters.Add(MoveTemp(Preview));
    if (FrontEnd)
    {
        if (!OpenWorld() || !AC2::ParseBlock(StartBlock, InitialBlock) || !LoadBlock(InitialBlock))
        {
            Error = TEXT("Could not open the rendering test scene.");
            return false;
        }
        SmokeAvatarEntering = true;
        return true;
    }
    if (!PlaceCharacter())
    {
        Error = TEXT("Could not place the test avatar.");
        return false;
    }
    if (auto* HUD = Cast<AAC2HUD>(PC->GetHUD()); HUD && HUD->CharacterUI)
        HUD->CharacterUI->NetworkEntered();
    return true;
}

void AAC2GameMode::UISmokeTick(float Delta)
{
#if WITH_EDITOR
    // A screenshot of the temporary default-grey material is not visual coverage.
    if(GShaderCompilingManager && GShaderCompilingManager->IsCompiling())return;
#endif
    UITime += Delta;
    auto Finish = [&](bool OK, const FString &Error) {
        FFileHelper::SaveStringToFile(
            OK ? TEXT("PASS") : TEXT("FAIL: ") + Error,
            *FPaths::Combine(FPaths::ProjectSavedDir(), TEXT("Diagnostics/AC2UI-smoke.txt")));
        UE_LOG(LogTemp, Display, TEXT("AC2 character UI smoke: %s %s"), OK ? TEXT("PASS") : TEXT("FAIL"),
               *Error);
        bUISmoke = false;
        FPlatformMisc::RequestExitWithStatus(false, OK ? 0 : 1);
    };
    if (UITime > 160)
    {
        Finish(false, TEXT("Timed out"));
        return;
    }
    auto *PC = GetWorld()->GetFirstPlayerController();
    auto *HUD = PC ? Cast<AAC2HUD>(PC->GetHUD()) : nullptr;
    if (!CharacterUIStarted || !HUD || !HUD->CharacterUI || bWaiting)
        return;
    if (!CharacterDataReady)
    {
        Finish(false, CharacterError);
        return;
    }
    auto UI = HUD->CharacterUI;
    auto Capture = [](const TCHAR *Name) {
        FScreenshotRequest::RequestScreenshot(
            FPaths::Combine(FPaths::ProjectSavedDir(), TEXT("Screenshots"), Name), true, false);
    };
    if (FParse::Param(FCommandLine::Get(), TEXT("AC2HUDInputSmoke")))
    {
        if (UITime < 1 || bRevealing || WaitingForExitAnimation) return;
        FString Error;
        if (UIStage == 0)
        {
            if (!StartSmokeAvatar(Error)) { Finish(false, Error); return; }
        }
        else
        {
            if (!InWorld() || !HUD->GameUI) return;
            if (!HUD->GameUI->SmokeCombatInput(UIStage - 1, Error)) { Finish(false, Error); return; }
            if (UIStage == 7) { Finish(true, TEXT("Combat button and disengage binding")); return; }
        }
        ++UIStage;
        UITime = 0;
        return;
    }
    if (FParse::Param(FCommandLine::Get(), TEXT("AC2AvatarPickingSmoke")))
    {
        if(bRevealing || UITime<1.f)return;
        if(UIStage==0)UI->Open(SAC2CharacterUI::EScreen::Create);
        else
        {
            if(UIStage==12 && UI->WaitingForAvatarAnimation())return;
            FString Error;
            if(!UI->SmokeAvatarPicking(UIStage-1,Error)){Finish(false,Error);return;}
            if(UIStage==12){Finish(true,TEXT("All ten avatars, overlap, empty-space rejection, scaled mouse routing and Empyrean selection animation"));return;}
            Capture(*FString::Printf(TEXT("AC2AvatarPicking-%02d.png"),UIStage));
        }
        ++UIStage;
        UITime=0; // Allow the rendered hover pose to advance between pointer probes.
        return;
    }
    if (FParse::Param(FCommandLine::Get(), TEXT("AC2PortraitSmoke")))
    {
        if (UITime < (UIStage + 1) * .75f) return;
        if (UIStage >= CharacterCatalog.Avatars.Num() * 8)
        { Finish(true, TEXT("Every race/sex at both height/build extremes; body/head framing, rotation and grounded feet")); return; }
        if (!UIStage) UI->Open(SAC2CharacterUI::EScreen::Create);
        const int32 Avatar = UIStage / 8;
        const bool Tall = (UIStage % 8) >= 4, Head = (UIStage % 4) >= 2;
        FString Error;
        if (!(UIStage % 2))
        {
            if (!UI->SmokeFraming(Avatar, Tall, Head, Error))
            { Finish(false, FString::Printf(TEXT("Avatar %d: %s"), Avatar, *Error)); return; }
        }
        else
        {
            if (!UI->AuditPortrait(Error)) { Finish(false, Error); return; }
            Capture(*FString::Printf(TEXT("AC2Portrait-%02d-%s-%s.png"), Avatar, Tall ? TEXT("max") : TEXT("min"), Head ? TEXT("head") : TEXT("body")));
        }
        ++UIStage;
        return;
    }
    if (UITime < (UIStage + 1) * 3.f)
        return;
    if (UIStage < 10)
    {
        if (!UI->SmokePreview(UIStage))
        {
            Finish(false, FString::Printf(TEXT("Avatar %d failed"), UIStage));
            return;
        }
        UE_LOG(LogTemp, Display, TEXT("AC2 UI preview verified: %d"), UIStage);
    }
    else if (UIStage == 10)
    {
        FString Error;
        if (!UI->SmokeAppearanceAudit(Error))
        {
            Finish(false, Error);
            return;
        }
        UI->SmokeCreatorPage(1);
    }
    else if (UIStage == 11)
        Capture(TEXT("AC2UI-creation-body.png"));
    else if (UIStage == 12)
        UI->SmokeCreatorPage(0);
    else if (UIStage == 13)
        Capture(TEXT("AC2UI-creation-head.png"));
    else if (UIStage == 14)
        UI->SmokeCreatorPage(2);
    else if (UIStage == 15)
        Capture(TEXT("AC2UI-creation-clothing.png"));
    else if (UIStage == 16)
        UI->SmokeCreatorPage(2, true);
    else if (UIStage == 17)
        Capture(TEXT("AC2UI-creation-name.png"));
    else if (UIStage == 18)
    {
        FString Error;
        if (!StartSmokeAvatar(Error))
        {
            Finish(false, Error);
            return;
        }
        HUD->GameUI->ToggleInventory();
        auto* Profile = Characters.Active();
        if (!Profile || Profile->Items.IsEmpty() || !Profile->Equip(0, CharacterCatalog, Error))
        {
            Finish(false, TEXT("Could not prepare equipped-item preview: ") + Error);
            return;
        }
    }
    else if (UIStage == 19)
        Capture(TEXT("AC2UI-inventory.png"));
    else if (UIStage == 20)
        HUD->GameUI->ToggleStats();
    else if (UIStage == 21)
        Capture(TEXT("AC2UI-stats.png"));
    else if (UIStage == 22)
    {
        FString Error;
        UI->Close();
        HUD->GameUI->ClosePanels();
        if (PC->IsMoveInputIgnored() || PC->bShowMouseCursor==Cast<AAC2PlayerController>(PC)->WantsMouseLook() ||
            !Cast<AAC2Explorer>(PC->GetPawn())->HasModel())
        {
            Finish(false, TEXT("World input or model not restored"));
            return;
        }
        UI->Open(SAC2CharacterUI::EScreen::Create);
        if(!UI->SmokeCreatorDrafts(Error)) {Finish(false,Error);return;}
        UI->SmokeCreatorPage(-1);
    }
    else if (UIStage == 23)
        Capture(TEXT("AC2UI-creation-lineup.png"));
    else if (UIStage == 24)
    {
        if (!UI->SmokeEyes(false))
        {
            Finish(false, TEXT("Eye FX preview failed"));
            return;
        }
    }
    else if (UIStage == 25)
        Capture(TEXT("AC2UI-empyrean-eyes-first.png"));
    else if (UIStage == 26)
        UI->SmokeEyes(true);
    else if (UIStage == 27)
        Capture(TEXT("AC2UI-empyrean-eyes-last.png"));
    else if (UIStage == 28)
    {
        // The preview avatar is already in the world. Finish the creator as a world-entry reply would.
        if (UI->IsOpen())
        {
            UI->NetworkEntered();
            return;
        }
        HUD->GameUI->ClosePanels();
        FString Error;
        if (!HUD->GameUI || !HUD->GameUI->Smoke(Error))
        {
            Finish(false, Error);
            return;
        }
        Characters.Active()->Health = 73;
        Characters.Active()->Vigor = 42;
        SpawnMob();
        TargetNext();
    }
    else if (UIStage == 29)
        Capture(TEXT("AC2UI-world-hud.png"));
    else if (UIStage == 30)
        HUD->GameUI->SmokeDraft();
    else if (UIStage == 31)
    {
        if (!HUD->GameUI->HasChatFocus())
        {
            Finish(false, TEXT("Chat entry did not receive Slate keyboard focus"));
            return;
        }
        Capture(TEXT("AC2UI-world-chat.png"));
    }
    else if (UIStage == 32)
    {
        HUD->GameUI->ToggleInventory();
        if (HUD->GameUI->ChatActive() || PC->IsMoveInputIgnored() || !HUD->GameUI->InventoryOpen())
        {
            Finish(false, TEXT("Chat to inventory focus handoff failed"));
            return;
        }
    }
    else if (UIStage == 33)
        Capture(TEXT("AC2UI-world-inventory.png"));
    else if (UIStage == 34)
    {
        UI->Close();
        HUD->GameUI->ClosePanels();
        PC->ConsoleCommand(TEXT("r.SetRes 1280x720w"));
        HUD->GameUI->SmokeDraft();
    }
    else if (UIStage == 35)
        Capture(TEXT("AC2UI-world-chat-1280.png"));
    else if (UIStage == 36)
        HUD->GameUI->ToggleStats();
    else if (UIStage == 37)
        Capture(TEXT("AC2UI-world-stats-1280.png"));
    else if (UIStage == 38)
        UI->Open(SAC2CharacterUI::EScreen::Select);
    else if (UIStage == 39)
        Capture(TEXT("AC2UI-character-selection.png"));
    else if (UIStage == 40)
    {
        UI->NetworkEntered();HUD->GameUI->ClosePanels();FString Error;
        if(!HUD->GameUI->SmokeShortcutNumbers(0,Error)){Finish(false,Error);return;}
    }
    else if (UIStage == 41)
        Capture(TEXT("AC2UI-shortcut-numbers-on.png"));
    else if (UIStage == 42)
    {
        FString Error;if(!HUD->GameUI->SmokeShortcutNumbers(1,Error)){Finish(false,Error);return;}
    }
    else if (UIStage == 43)
        Capture(TEXT("AC2UI-shortcut-numbers-off.png"));
    else if (UIStage == 44)
    {
        FString Error;if(!HUD->GameUI->SmokeShortcutNumbers(2,Error)){Finish(false,Error);return;}
        if(FParse::Param(FCommandLine::Get(),TEXT("AC2AudioSmoke"))){
            auto* Player=FAC2Audio::Get(GetWorld());
            if(!Player || Player->Plays<3){Finish(false,TEXT("Native audio device/UI routing failed"));return;}
            UE_LOG(LogTemp,Display,TEXT("AC2 audio smoke: native device open; %u DAT playback requests"),Player->Plays);
        }
        UI->Close();
        HUD->GameUI->ClosePanels();
        Characters.Active()->Health = Characters.Active()->Vigor = 100;
        if (PC->IsMoveInputIgnored() || PC->bShowMouseCursor==Cast<AAC2PlayerController>(PC)->WantsMouseLook())
        {
            Finish(false, TEXT("World input remained captured"));
            return;
        }
        Finish(true,
               TEXT("10 avatars and stable appearance camera; DAT fonts and selection labels; native HUD "
                    "and vitals; chat input/history/offline channels; inventory focus; persistence"));
    }
    ++UIStage;
}
