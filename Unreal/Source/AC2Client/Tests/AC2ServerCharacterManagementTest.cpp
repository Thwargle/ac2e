#include "AC2CharacterUI.h"
#include "AC2GameMode.h"
#include "Engine/Engine.h"
#include "Engine/GameInstance.h"
#include "Engine/World.h"
#include "GameFramework/WorldSettings.h"
#include "HAL/FileManager.h"
#include "Misc/AutomationTest.h"
#include "Misc/Paths.h"
#include "Misc/ScopeExit.h"
#include "Serialization/JsonSerializer.h"

#if WITH_DEV_AUTOMATION_TESTS
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FAC2ServerCharacterManagementTest, "AC2.Login.ServerCharacterManagement",
    EAutomationTestFlags::EditorContext | EAutomationTestFlags::EngineFilter)

bool FAC2ServerCharacterManagementTest::RunTest(const FString&)
{
    const auto Init = UWorld::InitializationValues().AllowAudioPlayback(false).RequiresHitProxies(false)
        .CreateNavigation(false).CreateAISystem(false).ShouldSimulatePhysics(false).CreateFXSystem(false);
    auto* World = UWorld::CreateWorld(EWorldType::Game, false, NAME_None, nullptr, true, ERHIFeatureLevel::Num, &Init);
    GEngine->CreateNewWorldContext(EWorldType::Game).SetCurrentWorld(World);
    World->SetGameInstance(NewObject<UGameInstance>(GEngine));
    World->GetWorldSettings()->DefaultGameMode = AAC2GameMode::StaticClass();
    World->SetGameMode(FURL());
    World->InitializeActorsForPlay(FURL());
    auto* Mode = World->GetAuthGameMode<AAC2GameMode>();
    World->SpawnActor<APlayerController>();
    ON_SCOPE_EXIT { Mode->Network.Reset(); World->DestroyWorld(false); GEngine->DestroyWorldContext(World); };

    const FString IcefireDat = FPaths::ConvertRelativePathToFull(FPaths::ProjectDir() / TEXT("../Saved/IcefireClient"));
    const bool HasIcefireFixture = IFileManager::Get().FileExists(*(IcefireDat / TEXT("portal.dat")));
    if (HasIcefireFixture)
        Mode->DatDirectory = IcefireDat;
    else
        AddInfo(TEXT("Using the configured server DATs because the optional Icefire fixture is absent."));
    Mode->DispatchBeginPlay();
    if (!TestTrue(TEXT("The server character catalog is available at login"), Mode->CharacterDataReady))
        return false;
    TSharedRef<SAC2CharacterUI> UI = SNew(SAC2CharacterUI).Mode(Mode);
    UI->DraftName = TEXT("Server Adventurer");
    UI->Create();
    TestTrue(TEXT("Creation requires a server roster"), Mode->Characters.Characters.IsEmpty());

    Mode->Network = MakeUnique<FAC2Network>(Mode);
    auto& Net = *Mode->Network;
    Net.PublicIcefire = HasIcefireFixture;
    Net.Locale = MakeUnique<FAC2DatArchive>();
    FString Error;
    if (!TestTrue(TEXT("Open server English data"), Net.Locale->Open(Mode->DatDirectory / TEXT("local_English.dat"), 3, Error)))
        return false;
    const FString ServerId = TEXT("2305843009213695062");
    auto Character = MakeShared<FJsonObject>();
    Character->SetStringField(TEXT("id"), ServerId);
    auto Roster = MakeShared<FJsonObject>();
    Roster->SetStringField(TEXT("event"), TEXT("characters"));
    Roster->SetArrayField(TEXT("characters"), {MakeShared<FJsonValueObject>(Character)});
    Net.Handle(Roster);
    TestEqual(TEXT("The server roster supplies the selected ID"), Mode->Characters.ActiveId, ServerId);
    void* Commands = nullptr;
    if (!TestTrue(TEXT("Capture the Enter World bridge request"), FPlatformProcess::CreatePipe(Commands, Net.Write, true)))
        return false;
    ON_SCOPE_EXIT { FPlatformProcess::ClosePipe(Commands, Net.Write); Net.Write = nullptr; };
    auto ReadRequest = [&]() {
        TSharedPtr<FJsonObject> Request;
        const FString Sent = FPlatformProcess::ReadPipe(Commands);
        FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(Sent), Request);
        return Request;
    };

    UI->Create();
    auto Create = ReadRequest();
    if (!TestTrue(TEXT("Create emits a bridge request"), Create.IsValid())) return false;
    TestEqual(TEXT("Create uses the server"), Create->GetStringField(TEXT("command")), FString(TEXT("create")));
    TestEqual(TEXT("The requested name reaches the server"), Create->GetStringField(TEXT("name")), UI->DraftName);
    TestEqual(TEXT("Character creation waits for a server response"), Mode->Characters.Characters.Num(), 1);

    Net.Handle(Roster);
    UI->SmokeEnter();
    auto Enter = ReadRequest();
    if (!TestTrue(TEXT("Enter World emits a bridge request"), Enter.IsValid())) return false;
    TestEqual(TEXT("Enter World uses the server"), Enter->GetStringField(TEXT("command")), FString(TEXT("enter")));
    TestEqual(TEXT("Enter World sends the selected server ID"), Enter->GetStringField(TEXT("id")), ServerId);
    TestEqual(TEXT("Entry awaits the server"), Net.Phase, FString(TEXT("entering")));

    Net.Handle(Roster);
    UI->Screen = SAC2CharacterUI::EScreen::Select;
    UI->CreatorAction(FAC2UILayout::Token(TEXT("DeleteButton")));
    UI->CreatorAction(FAC2UILayout::Token(TEXT("YesButton")));
    auto Delete = ReadRequest();
    if (!TestTrue(TEXT("Confirmed deletion emits a bridge request"), Delete.IsValid())) return false;
    TestEqual(TEXT("Delete uses the server"), Delete->GetStringField(TEXT("command")), FString(TEXT("delete")));
    TestEqual(TEXT("Deletion targets the selected ID"), Delete->GetStringField(TEXT("id")), ServerId);
    TestNotNull(TEXT("The character stays in the roster until acknowledged"), Mode->Characters.Active());
    auto Deleted = MakeShared<FJsonObject>();
    Deleted->SetStringField(TEXT("event"), TEXT("deleted"));
    Deleted->SetStringField(TEXT("id"), ServerId);
    Net.Handle(Deleted);
    TestTrue(TEXT("Server acknowledgement removes the character"), Mode->Characters.Characters.IsEmpty());

    Net.Handle(Roster);
    Net.SetStatus(TEXT("disconnected"), TEXT("Connection closed"));
    UI->Create();
    UI->SmokeEnter();
    TestTrue(TEXT("Disconnect clears the roster"), Mode->Characters.Characters.IsEmpty() && Mode->Characters.ActiveId.IsEmpty());
    TestTrue(TEXT("Disconnected actions send nothing"), FPlatformProcess::ReadPipe(Commands).IsEmpty());
    return true;
}
#endif
